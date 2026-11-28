//! What goes up to copies in the card's memory goes up as it was when its
//! submission was prepared (`VICTORY_SEND_OWN`, on by default; `0`: as
//! before).
//!
//! The sends were copies out of the copies' CPU sides, which the card makes
//! when it comes to the submission. By then later submissions are prepared
//! (two frames of them with `VICTORY_RELAY`), and their refreshes have
//! written the same CPU sides: the earlier submission's shaders then read a
//! later one's bytes. For what the title's CPU writes that is as on the
//! console (it does not write what the card still reads). But the title's
//! own buffer copies are commands in its lists, and those are done by us
//! when a submission is prepared: "a value to a buffer, a draw that reads
//! it" in one submission and the same with another value in the next is
//! ordinary, and both draws read the second value.
//!
//! So each submission's bytes are taken out of the CPU sides into memory of
//! the submission's own when they are taken from the dirty lists, and the
//! card copies them from there. Runs of a few words, which a refresh that
//! sends only what changed makes many of, go as pairs of offset and value,
//! stored by one dispatch per copy; the others as a copy each.

use super::*;
use crate::shadow::Shadow;

pub(super) fn own() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_SEND_OWN").is_none_or(|v| v != "0"))
}

/// Runs up to this many bytes go as pairs.
const SHORT: usize = 256;

/// Whether a run of `len` bytes at offset `at` of a copy goes as pairs.
fn short(at: usize, len: usize) -> bool {
    len <= SHORT && at.is_multiple_of(4) && len.is_multiple_of(4)
}

/// Whether a run of `len` bytes at offset `at` of a copy in the card's memory
/// is no copy command of its own, but pairs of one dispatch.
pub(crate) fn goes_as_words(at: usize, len: usize) -> bool {
    own() && short(at, len)
}

/// Whether the title's bytes that go in under flights' writes
/// (`Shadow::merge_under_writes`) go in by whole words
/// (`VICTORY_UNDER_WORDS=0`: by the bytes that changed, as before).
///
/// By bytes nearly every run (a float's three low bytes) was a copy command
/// of its own, and a submission with more than 4,096 of them stood until the
/// flights had landed: 4 to 14 ms of a steady frame (session play-1125-0203:
/// "more changed runs than a submission sends up"), for some 20 KB. Whole
/// words are pairs of one dispatch, and are not counted.
///
/// A word is taken to be the title's or the shaders', not shared: where the
/// title changed a byte of a word of which a flight's shader writes another
/// byte, that byte is as it was before the flight. The landing rests on the
/// same ([`crate::shadow::exact_back`]).
pub(crate) fn words_under() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| own() && std::env::var_os("VICTORY_UNDER_WORDS").is_none_or(|v| v != "0"))
}

const SCATTER: &str = r#"
#define RS "RootConstants(num32BitConstants=2, b0), SRV(t0), UAV(u0)"
cbuffer Part : register(b0) { uint at; uint count; };
ByteAddressBuffer pairs : register(t0);
RWByteAddressBuffer card : register(u0);
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    if (id.x >= count) return;
    uint2 p = pairs.Load2(at + id.x * 8u);
    card.Store(p.x, p.y);
}
"#;

struct Pass {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
}

fn pass(host: &Host) -> Option<&'static Pass> {
    static PASS: OnceLock<Option<Pass>> = OnceLock::new();
    PASS.get_or_init(|| {
        let code = compile(SCATTER, windows::core::s!("main"), windows::core::s!("cs_5_1")).ok()?;
        // SAFETY: the code lives through the calls; the root signature is
        // inside it.
        unsafe {
            let root: ID3D12RootSignature = host.device.CreateRootSignature(0, &code).ok()?;
            let pso: ID3D12PipelineState = host
                .device
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE {
                        pShaderBytecode: code.as_ptr().cast(),
                        BytecodeLength: code.len(),
                    },
                    ..Default::default()
                })
                .ok()?;
            name(&pso, || "victory: changed words sent to the card".into());
            Some(Pass { root, pso })
        }
    })
    .as_ref()
}

/// Memory a submission's sends come from, mapped.
pub(super) struct Memory {
    buffer: ID3D12Resource,
    data: usize,
    size: u64,
}

// SAFETY: a D3D12 object (free-threaded) and its mapping, with one owner.
unsafe impl Send for Memory {}

pub(super) enum Blocks {
    One(Memory),
    Many(Vec<Memory>),
}

impl Blocks {
    fn at(&self, index: usize) -> &Memory {
        let blocks = match self {
            Self::One(memory) => std::slice::from_ref(memory),
            Self::Many(blocks) => blocks.as_slice(),
        };
        &blocks[index]
    }

    pub(super) fn retire(self) {
        self.return_to(&SPARE, kept());
    }

    fn return_to(self, pool: &Mutex<Vec<Memory>>, limit: u64) {
        let mut spare = pool.lock().unwrap_or_else(|e| e.into_inner());
        match self {
            Self::One(memory) => spare.push(memory),
            Self::Many(blocks) => spare.extend(blocks),
        }
        spare.sort_unstable_by_key(|m| m.size);
        let mut total = spare.iter().map(|m| m.size).sum::<u64>();
        while total > limit {
            total -= spare.pop().unwrap().size;
        }
    }
}

/// What submissions that have run gave back.
static SPARE: Mutex<Vec<Memory>> = Mutex::new(Vec::new());

/// At most this much is kept (of the card's memory, with [`on_card`]).
fn kept() -> u64 {
    if on_card() { 256 << 20 } else { 768 << 20 }
}

/// Whether the memory lies in the card's memory, written by the CPU through
/// the bus (`VICTORY_SEND_BAR=1`): the copies on the card's drawing queue, which
/// nothing overlaps, then cross no bus. In a captured frame they took 5.4 ms of
/// the card's 30 (342 copies), and take 0.4 this way; but filling it takes the
/// submitting thread 8-9 ms a frame instead of 3 (73-93 MB, run card-3 against
/// card-1), so it is a loss while the card waits for that thread: off by
/// default.
fn on_card() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_SEND_BAR").is_some_and(|v| v == "1"))
}

fn best_fit(capacities: impl Iterator<Item = u64>, size: u64) -> Option<usize> {
    capacities.enumerate().filter(|(_, free)| *free >= size).min_by_key(|(_, free)| *free).map(|(i, _)| i)
}

fn new_memory(host: &Host, size: u64) -> Option<Memory> {
    let mapped = if on_card() { host.mapped_card_buffer(size, false) } else { None };
    let (buffer, data) = match mapped {
        Some(made) => made,
        None => host.upload_buffer(size)?,
    };
    name(&buffer, || "bytes a submission sends up".into());
    Some(Memory {
        buffer,
        data: data as usize,
        size,
    })
}

/// Since the last frame-rate line: bytes copied, runs copied, words stored,
/// microseconds of taking them out of the CPU sides.
pub(super) static STATS: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// One copy's sends: ranges copied (offset in the copy, in the memory,
/// bytes), and its pairs (where in the memory, how many).
struct Copy {
    block: usize,
    runs: Vec<(usize, u64, usize)>,
    pairs: (u64, u32),
}

/// Where a submission's bytes are taken to.
pub(super) struct Own {
    memory: Blocks,
    copies: Vec<Copy>,
}

/// Runs whose pairs are one piece of work.
const RUNS_AT_A_TIME: usize = 4096;

/// Takes what `dirty` sends up out of the CPU sides.
pub(super) fn take(host: &Host, dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)]) -> Option<Own> {
    static SEGMENTS: OnceLock<bool> = OnceLock::new();
    let segments = *SEGMENTS.get_or_init(|| std::env::var_os("VICTORY_STAGE_SEGMENTS").is_some_and(|v| v == "1"));
    take_with(host, dirty, &SPARE, kept(), segments)
}

fn take_with(
    host: &Host,
    dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)],
    pool: &Mutex<Vec<Memory>>,
    limit: u64,
    segments: bool,
) -> Option<Own> {
    let began = std::time::Instant::now();
    pass(host)?;
    // Runs of whole words of the copy: only those are pairs. (A byte beside
    // them in a word may be the card's.)
    let short = |&(a, b): &(usize, usize)| short(a, b - a);
    let mut at = 0u64;
    let mut copies = Vec::with_capacity(dirty.len());
    for (_, ranges) in dirty {
        let mut runs = Vec::new();
        for &(a, b) in ranges.iter().filter(|r| !short(r)) {
            runs.push((a, at, b - a));
            at += ((b - a) as u64).next_multiple_of(16);
        }
        let words: usize = ranges.iter().filter(|r| short(r)).map(|r| (r.1 - r.0) / 4).sum();
        copies.push(Copy { block: 0, runs, pairs: (at, words as u32) });
        at += (words as u64 * 8).next_multiple_of(16);
    }
    if at == 0 {
        return None;
    }
    let memory = upload_blocks(pool, limit, segments, &mut copies, at, |size| new_memory(host, size))?;
    let mut moves: Vec<(usize, usize, usize)> = Vec::new();
    let mut work: Vec<(usize, &[(usize, usize)], usize)> = Vec::new();
    for ((shadow, ranges), copy) in dirty.iter().zip(&copies) {
        let memory = memory.at(copy.block);
        let from = shadow.card_data() as usize;
        moves.extend(copy.runs.iter().map(|&(a, to, n)| (from + a, memory.data + to as usize, n)));
        // (80,000 runs of some words a frame: in pieces of work.)
        let mut to = memory.data + copy.pairs.0 as usize;
        for ranges in ranges.chunks(RUNS_AT_A_TIME) {
            let words: usize = ranges.iter().filter(|r| short(r)).map(|r| (r.1 - r.0) / 4).sum();
            if words > 0 {
                work.push((from, ranges, to));
                to += words * 8;
            }
        }
    }
    let one = |i: usize| {
        let (from, ranges, to) = work[i];
        let mut to = to as *mut [u32; 2];
        for &(a, b) in ranges.iter().filter(|r| short(r)) {
            for offset in (a..b).step_by(4) {
                // SAFETY: inside the copy's mapping (its CPU side, which
                // the thread that asked, and waits, alone writes in these
                // ranges) and inside the memory, which has room for every
                // pair, a piece of work's behind the last one's.
                unsafe {
                    let word = ((from + offset) as *const u32).read_unaligned();
                    to.write([offset as u32, word]);
                    to = to.add(1);
                }
            }
        }
    };
    crate::land::each_under(work.len(), &one);
    STATS[0].fetch_add(moves.iter().map(|m| m.2 as u64).sum(), Ordering::Relaxed);
    STATS[1].fetch_add(moves.len() as u64, Ordering::Relaxed);
    STATS[2].fetch_add(copies.iter().map(|c| u64::from(c.pairs.1)).sum(), Ordering::Relaxed);
    crate::shadow::copy_all(moves);
    STATS[3].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
    Some(Own { memory, copies })
}

/// Keep all bulk runs and scatter pairs for one destination in the same source block.
/// Only oversized submissions may borrow several blocks (VICTORY_STAGE_SEGMENTS=1).
fn upload_blocks(
    pool: &Mutex<Vec<Memory>>,
    limit: u64,
    segments: bool,
    copies: &mut [Copy],
    total: u64,
    allocate: impl FnOnce(u64) -> Option<Memory>,
) -> Option<Blocks> {
    let mut spare = pool.lock().unwrap_or_else(|e| e.into_inner());
    if total <= limit || !segments || spare.is_empty() {
        if let Some(i) = best_fit(spare.iter().map(|m| m.size), total) {
            return Some(Blocks::One(spare.swap_remove(i)));
        }
        drop(spare);
        // Round up only if a block of that size can be kept for another submission.
        let size = total.max(8 << 20).checked_next_power_of_two().filter(|size| *size <= limit).unwrap_or(total);
        return allocate(size).map(Blocks::One);
    }

    let mut blocks: Vec<Memory> = Vec::new();
    let mut used: Vec<u64> = Vec::new();
    let mut old = 0;
    let mut remainder = 0;
    for copy in copies {
        let end = copy.pairs.0 + (u64::from(copy.pairs.1) * 8).next_multiple_of(16);
        let size = end - old;
        if size == 0 {
            copy.pairs.0 = 0;
            continue;
        }
        let fit = best_fit(blocks.iter().zip(&used).map(|(m, used)| m.size - used), size).or_else(|| {
            let i = best_fit(spare.iter().map(|m| m.size), size)?;
            blocks.push(spare.swap_remove(i));
            used.push(0);
            Some(blocks.len() - 1)
        });
        // Block zero is allocated after the pool lock is released.
        let cursor = match fit {
            Some(i) => {
                copy.block = i + 1;
                &mut used[i]
            }
            None => &mut remainder,
        };
        for (_, offset, _) in &mut copy.runs {
            *offset = *cursor + (*offset - old);
        }
        copy.pairs.0 = *cursor + (copy.pairs.0 - old);
        *cursor += size;
        old = end;
    }
    drop(spare);
    debug_assert_eq!(old, total);
    debug_assert!(remainder > 0); // The submission exceeds the entire pool's limit.
    let Some(extra) = allocate(remainder) else {
        Blocks::Many(blocks).return_to(pool, limit);
        return None;
    };
    blocks.insert(0, extra);
    Some(Blocks::Many(blocks))
}

impl Own {
    /// Records the sends into `list`; the copies that `looked` says are in
    /// `COPY_DEST`, the others in the common state. Those with a "before" are
    /// left readable by compute shaders.
    ///
    /// # Safety
    /// An open list of ours, whose compute state is set anew behind this.
    pub(super) unsafe fn record(
        &self,
        host: &Host,
        list: &ID3D12GraphicsCommandList,
        dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)],
        looked: impl Fn(&Shadow) -> bool,
    ) {
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let dest = D3D12_RESOURCE_STATE_COPY_DEST;
        let (mut first, mut last) = (Vec::new(), Vec::new());
        for ((shadow, _), copy) in dirty.iter().zip(&self.copies) {
            for &(a, from, n) in &copy.runs {
                // SAFETY: the caller's; live buffers, ranges inside them.
                unsafe { list.CopyBufferRegion(&shadow.buffer, a as u64, &self.memory.at(copy.block).buffer, from, n as u64) };
            }
            let mut state = (looked(shadow) || !copy.runs.is_empty()).then_some(dest);
            if copy.pairs.1 > 0 {
                if let Some(was) = state {
                    first.push(transition(&shadow.buffer, was, write));
                }
                state = Some(write);
            }
            let hashed = shadow.card_sides().is_some_and(|(_, before, _)| before.is_some());
            if let Some(was) = state
                && hashed
                && (!copy.runs.is_empty() || copy.pairs.1 > 0)
            {
                last.push(transition(&shadow.buffer, was, read));
            }
        }
        // SAFETY: the caller's; live objects.
        unsafe {
            if !first.is_empty() {
                list.ResourceBarrier(&first);
            }
            if let Some(pass) = pass(host)
                && self.copies.iter().any(|c| c.pairs.1 > 0)
            {
                list.SetComputeRootSignature(&pass.root);
                list.SetPipelineState(&pass.pso);
                let mut bound = None;
                for ((shadow, _), copy) in dirty.iter().zip(&self.copies).filter(|(_, c)| c.pairs.1 > 0) {
                    if bound != Some(copy.block) {
                        list.SetComputeRootShaderResourceView(1, self.memory.at(copy.block).buffer.GetGPUVirtualAddress());
                        bound = Some(copy.block);
                    }
                    list.SetComputeRootUnorderedAccessView(2, shadow.buffer.GetGPUVirtualAddress());
                    const MOST: u32 = 64 * D3D12_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION;
                    let (at, words) = copy.pairs;
                    let mut done = 0;
                    while done < words {
                        let n = (words - done).min(MOST);
                        let constants = [at as u32 + done * 8, n];
                        list.SetComputeRoot32BitConstants(0, 2, constants.as_ptr().cast(), 0);
                        list.Dispatch(n.div_ceil(64), 1, 1);
                        done += n;
                    }
                }
            }
            if !last.is_empty() {
                list.ResourceBarrier(&last);
            }
        }
    }

    /// The memory, to be kept until the submission has run.
    pub(super) fn memory(self) -> Blocks {
        self.memory
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn allocation_slack_only_for_blocks_that_can_be_kept() {
        let pool = Mutex::default();
        let mib = 1 << 20;
        for (size, expected) in [(1, 8 * mib), (300 * mib, 512 * mib), (513 * mib, 513 * mib), (1025 * mib, 1025 * mib)] {
            let result = upload_blocks(&pool, 768 * mib, false, &mut [], size, |requested| {
                assert_eq!(requested, expected);
                None
            });
            assert!(result.is_none());
        }
    }

    // Run with VICTORY_SEND_BAR=1 and --ignored --nocapture on a ReBAR-capable adapter.
    #[test]
    #[ignore = "measures process-local DXGI usage on a GPU supporting upload heaps"]
    fn measure_segmented_device_local_uploads() {
        const MIB: u64 = 1 << 20;
        let host = host().unwrap();
        assert!(on_card() && host.mapped_card_memory(), "requires VICTORY_SEND_BAR=1 and a GPU upload heap");
        for segments in [false, true, true, false] {
            let before = host.video_memory().unwrap()[1];
            let pool = Mutex::new(vec![new_memory(host, 38 * MIB).unwrap(), new_memory(host, 26 * MIB).unwrap()]);
            let mut total = 0;
            let mut copies = [26, 19, 41, 19].map(|mib| {
                let offset = total;
                total += mib * MIB;
                Copy { block: 0, runs: vec![(0, offset, (mib * MIB) as usize)], pairs: (total, 0) }
            });
            let blocks = upload_blocks(&pool, 64 * MIB, segments, &mut copies, total, |size| new_memory(host, size)).unwrap();
            let after = host.video_memory().unwrap()[1];
            let mut props = D3D12_HEAP_PROPERTIES::default();
            // SAFETY: query of a live buffer.
            unsafe { blocks.at(0).buffer.GetHeapProperties(Some(&mut props), None).unwrap() };
            assert_eq!(props.Type, D3D12_HEAP_TYPE_GPU_UPLOAD);
            assert_eq!(blocks.at(0).size / MIB, if segments { 41 } else { 105 });
            eprintln!("segments={segments}, local usage grew by {:.2} MiB", (after as f64 - before as f64) / MIB as f64);
        }
    }

    #[test]
    fn failed_remainder_allocation_returns_retired_blocks() {
        let Some(host) = host() else { return };
        let pool = Mutex::new(vec![new_memory(host, 64).unwrap()]);
        let mut copies = [
            Copy { block: 0, runs: vec![(0, 0, 64)], pairs: (64, 0) },
            Copy { block: 0, runs: vec![(0, 64, 80)], pairs: (144, 0) },
        ];
        let result = upload_blocks(&pool, 64, true, &mut copies, 144, |size| {
            assert_eq!(size, 80);
            None
        });
        assert!(result.is_none());
        let spare = pool.lock().unwrap();
        assert_eq!(spare.len(), 1);
        assert_eq!(spare[0].size, 64);
    }

    #[test]
    fn segmented_bulk_and_scatter_match_single_buffer_readback() {
        let Some(host) = host() else {
            eprintln!("skipping upload readback: no D3D12 host");
            return;
        };
        const WIDTH: usize = 1024;
        let bulk = [384, 272, 624, 272];
        let input: Vec<Vec<u8>> = (0..bulk.len())
            .map(|i| (0..WIDTH).map(|j| (73 * i + 11 * j) as u8).collect())
            .collect();
        let mut expected = vec![0xa5; bulk.len() * WIDTH];
        let mut dirty = Vec::new();
        for (i, bytes) in input.iter().enumerate() {
            let shadow = crate::shadow::by_address(bytes.as_ptr() as u64, WIDTH as u64).unwrap();
            let ranges = vec![(0, bulk[i]), (832, 840), (900, 904)];
            for &(a, b) in &ranges {
                expected[i * WIDTH + a..i * WIDTH + b].copy_from_slice(&bytes[a..b]);
            }
            // SAFETY: the live shadow owns a separate CPU mapping of WIDTH bytes.
            unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), shadow.card_data().cast_mut(), WIDTH) };
            dirty.push((shadow, ranges));
        }
        let (initial, data) = host.upload_buffer(WIDTH as u64).unwrap();
        // SAFETY: the upload buffer is mapped for WIDTH bytes.
        unsafe { data.write_bytes(0xa5, WIDTH) };
        for segments in [false, true] {
            let pool = Mutex::new(vec![new_memory(host, 608).unwrap(), new_memory(host, 416).unwrap()]);
            let own = take_with(host, &dirty, &pool, 1024, segments).unwrap();
            if segments {
                assert_eq!(own.copies.iter().map(|c| c.block).collect::<Vec<_>>(), [1, 2, 0, 2]);
                assert_eq!(own.memory.at(0).size, 656);
                assert!(pool.lock().unwrap().is_empty());
            } else {
                assert_eq!(own.memory.at(0).size, 1680);
            }
            let back = host.read_back_buffer(expected.len() as u64).unwrap();
            let list = host.new_list().unwrap();
            // SAFETY: all resources live through synchronous execution. Every copy fits its buffer.
            unsafe {
                for (shadow, _) in &dirty {
                    list.list.CopyBufferRegion(&shadow.buffer, 0, &initial, 0, WIDTH as u64);
                }
                own.record(host, &list.list, &dirty, |_| true);
                for (i, (shadow, _)) in dirty.iter().enumerate() {
                    list.list.ResourceBarrier(&[transition(&shadow.buffer, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                    list.list.CopyBufferRegion(&back, (i * WIDTH) as u64, &shadow.buffer, 0, WIDTH as u64);
                }
                list.close();
                host.execute_sync_internal(&list);
                let mut data = std::ptr::null_mut();
                back.Map(0, None, Some(&mut data)).unwrap();
                let seen = std::slice::from_raw_parts(data.cast::<u8>(), expected.len());
                assert_eq!(seen.iter().zip(&expected).position(|(a, b)| a != b), None, "first mismatched byte, segments={segments}");
                back.Unmap(0, None);
            }
            own.memory().return_to(&pool, 1024);
            assert_eq!(pool.lock().unwrap().iter().map(|m| m.size).collect::<Vec<_>>(), [416, 608]);
        }
    }
}
