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

pub(super) enum Blocks { One(Memory), Many(Vec<Memory>) }
impl Blocks {
    fn at(&self, index: usize) -> &Memory { match self { Self::One(m)=>m,Self::Many(v)=>&v[index] } }
    pub(super) fn retire(self) { match self { Self::One(m)=>give_back(m), Self::Many(v)=>{for m in v {give_back(m)}} } }
}
// SAFETY: a D3D12 object (free-threaded) and its mapping, with one owner.
unsafe impl Send for Memory {}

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

fn memory(host: &Host, size: u64) -> Option<Memory> {
    {
        let mut spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
        let fit = spare.iter().enumerate().filter(|(_, m)| m.size >= size).min_by_key(|(_, m)| m.size).map(|(i, _)| i);
        if let Some(i) = fit {
            return Some(spare.swap_remove(i));
        }
    }
    new_memory(host, allocation_size(size, kept()))
}

// Leave headroom for reuse only if the rounded block itself can be retained.
fn allocation_size(request: u64, budget: u64) -> u64 {
    request.max(8 << 20).checked_next_power_of_two()
        .filter(|&rounded| rounded <= budget).unwrap_or(request)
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

/// The submission has run.
pub(super) fn give_back(memory: Memory) {
    let budget = kept();
    if memory.size > budget {
        return; // Never reusable: release the D3D12 resource without taking SPARE.
    }
    let evicted = {
        let mut spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
        spare.push(memory);
        // Was within budget before the push. Removing the largest (at least
        // as large as the added block) is always sufficient. Order is not
        // needed: consumers already find the smallest fitting block.
        if spare.iter().map(|m| m.size).sum::<u64>() > budget {
            let i = spare.iter().enumerate().max_by_key(|(_, m)| m.size).unwrap().0;
            Some(spare.swap_remove(i))
        } else {
            None
        }
    };
    drop(evicted); // No allocator or driver destruction inside the pool lock.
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
    used: u64,
}

/// Runs whose pairs are one piece of work.
const RUNS_AT_A_TIME: usize = 4096;

/// Takes what `dirty` sends up out of the CPU sides.
pub(super) fn take(host: &Host, dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)]) -> Option<Own> {
    take_with(host, dirty, |copies, at| {
        if at > kept() && !upq::wants(at) && std::env::var_os("VICTORY_STAGE_SEGMENTS").is_some_and(|v| v == "1") {
            segmented(host, copies, at)
        } else {
            Some(Blocks::One(memory(host, at)?))
        }
    })
}

fn take_with(host: &Host, dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)],
    allocate: impl FnOnce(&mut [Copy], u64) -> Option<Blocks>) -> Option<Own> {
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
        copies.push(Copy { block:0,runs, pairs: (at, words as u32) });
        at += (words as u64 * 8).next_multiple_of(16);
    }
    if at == 0 {
        return None;
    }
    let memory = allocate(&mut copies, at)?;
    let mut moves: Vec<(usize, usize, usize)> = Vec::new();
    let mut work: Vec<(usize, &[(usize, usize)], usize)> = Vec::new();
    for ((shadow, ranges), copy) in dirty.iter().zip(&copies) {
        let memory=memory.at(copy.block);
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
    Some(Own { memory, copies, used: at })
}

/// Rebase each complete group (bulk copies and scatter pairs) to one block.
fn assign(group:&mut Copy, old:u64, new:u64, block:usize){
    for (_,off,_) in &mut group.runs { *off=(*off-old)+new; }
    group.pairs.0=(group.pairs.0-old)+new; group.block=block;
}
fn segmented(host:&Host,copies:&mut [Copy],total:u64)->Option<Blocks>{
    let mut spare=SPARE.lock().unwrap_or_else(|e|e.into_inner());
    if spare.is_empty() {
        drop(spare);
        // Original offsets already target block zero. No groups to rebase
        // and no shared pool lock across resource creation or planning.
        return Some(Blocks::One(new_memory(host, total)?));
    }
    let mut blocks:Vec<Memory>=Vec::new(); let mut used=Vec::<u64>::new();
    let mut remainder=0; let mut old=0;
    for c in copies {
        let end=c.pairs.0+(u64::from(c.pairs.1)*8).next_multiple_of(16); let size=end-old;
        // Select best fit, using only blocks already retired; no speculative allocation.
        let mut hit=used.iter().enumerate().filter(|(i,u)|blocks[*i].size-**u>=size).min_by_key(|(i,u)|blocks[*i].size-**u).map(|(i,_)|i);
        if hit.is_none() && size!=0 { if let Some(i)=spare.iter().enumerate().filter(|(_,m)|m.size>=size).min_by_key(|(_,m)|m.size).map(|(i,_)|i){ blocks.push(spare.swap_remove(i));used.push(0);hit=Some(used.len()-1); } }
        if let Some(i)=hit { assign(c,old,used[i],i+1);used[i]+=size; } else {assign(c,old,remainder,0);remainder+=size;} old=end;
    }
    drop(spare);debug_assert_eq!(old,total);
    // An oversized submission exceeds the entire spare budget, so always has a remainder.
    let extra=match new_memory(host,remainder){Some(m)=>m,None=>{for m in blocks{give_back(m)}return None}};
    blocks.insert(0,extra);Some(Blocks::Many(blocks))
}
#[test]
fn segmented_rebase_preserves_runs_and_scatter_alignment(){
    let mut c=Copy{block:0,runs:vec![(9,128,17),(100,160,256)],pairs:(416,3)};
    assign(&mut c,128,16,2);assert_eq!(c.runs,[(9,16,17),(100,48,256)]);assert_eq!(c.pairs,(304,3));assert_eq!(c.block,2);
}
impl Own {
    /// Used extent, including the packed scatter pairs, for the copy queue.
    pub(super) fn source(&self) -> Option<(&ID3D12Resource, u64)> {
        match &self.memory { Blocks::One(m) => Some((&m.buffer, self.used)), Blocks::Many(_) => None }
    }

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
        from: Option<&ID3D12Resource>,
    ) {
        let source = |block| from.unwrap_or_else(|| &self.memory.at(block).buffer);
        let read = D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE;
        let write = D3D12_RESOURCE_STATE_UNORDERED_ACCESS;
        let dest = D3D12_RESOURCE_STATE_COPY_DEST;
        let (mut first, mut last) = (Vec::new(), Vec::new());
        for ((shadow, _), copy) in dirty.iter().zip(&self.copies) {
            for &(a, from, n) in &copy.runs {
                // SAFETY: the caller's; live buffers, ranges inside them.
                unsafe { list.CopyBufferRegion(&shadow.buffer, a as u64, source(copy.block), from, n as u64) };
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
                let mut bound=None;
                for ((shadow, _), copy) in dirty.iter().zip(&self.copies).filter(|(_, c)| c.pairs.1 > 0) {
                    if bound!=Some(copy.block) { list.SetComputeRootShaderResourceView(1,source(copy.block).GetGPUVirtualAddress()); bound=Some(copy.block); }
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

#[test]
fn round_only_to_retainable_sizes() {
    const M: u64 = 1 << 20;
    for (request, expected) in [(1, 8*M), (257*M, 512*M), (512*M, 512*M),
        (512*M+1, 512*M+1), (513*M, 513*M), (768*M, 768*M),
        (768*M+1, 768*M+1), (u64::MAX, u64::MAX)] {
        assert_eq!(allocation_size(request, 768*M), expected);
    }
    assert_eq!(allocation_size(129*M, 256*M), 256*M);
}

#[test]
#[ignore = "native D3D12 allocation of a 513 MiB upload buffer in an isolated test process"]
fn retain_and_reuse_513_mib_upload() {
    let host = host().expect("D3D12 host required");
    let size = 513 << 20;
    assert_eq!(kept(), 768 << 20);
    let block = memory(host, size).expect("upload");
    let addr = unsafe { block.buffer.GetGPUVirtualAddress() };
    assert_eq!(unsafe { block.buffer.GetDesc() }.Width, size);
    give_back(block);
    assert!(SPARE.lock().unwrap().iter().any(|m| m.size == size && unsafe { m.buffer.GetGPUVirtualAddress() } == addr));
    let second = memory(host, size).expect("reuse");
    assert_eq!(unsafe { second.buffer.GetGPUVirtualAddress() }, addr);
}

#[test]
#[ignore = "requires D3D12 and an isolated upload pool"]
fn mixed_uploads_read_back_exactly_from_retired_and_new_blocks() {
    let host = host().expect("D3D12 host required");
    const N: usize = 1024;
    let mut src: Vec<Vec<u8>> = (0..4).map(|k| (0..N).map(|i| (13*i + 57*k + i/251) as u8).collect()).collect();
    let dirty: Vec<_> = src.iter_mut().map(|bytes| {
        let dest = host.uav_buffer(N as u64).unwrap();
        (Shadow::upload_test_target(dest, bytes), vec![(16, 528), (600, 616)])
    }).collect();
    // Each group occupies 544 bytes; exercise both spare and fresh bindings
    // across the two runs, including repeated use at nonzero offsets.
    for reuse in [false, true] {
        assert!(SPARE.lock().unwrap().is_empty());
        if reuse { give_back(new_memory(host, 1088).unwrap()); }
        let own = take_with(host, &dirty, |copies, at| segmented(host, copies, at)).unwrap();
        let ids: Vec<_> = own.copies.iter().map(|c| c.block).collect();
        assert_eq!(ids, if reuse { [1,1,0,0] } else { [0;4] });
        assert_eq!(matches!(own.memory, Blocks::Many(_)), reuse);
        let init = new_memory(host, N as u64).unwrap();
        let back = host.read_back_buffer((N*dirty.len()) as u64).unwrap();
        let list = host.new_list().unwrap(); list.close(); list.reset();
        // SAFETY: sources, list, and readback stay alive through the fence;
        // every destination is initialized before its partial update.
        unsafe {
            std::ptr::write_bytes(init.data as *mut u8, 0xA7, N);
            for (shadow, _) in &dirty { list.list.CopyBufferRegion(&shadow.buffer, 0, &init.buffer, 0, N as u64); }
            let slot = own.source().map(|(source, used)| upq::send(host, host.queue(), source, used).expect("copy queue"));
            assert_eq!(slot.is_some(), !reuse);
            own.record(host, &list.list, &dirty, |_| true, slot.as_ref().and_then(upq::Slot::bounce));
            for (k,(shadow,_)) in dirty.iter().enumerate() {
                list.list.ResourceBarrier(&[transition(&shadow.buffer, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
                list.list.CopyBufferRegion(&back, (k*N) as u64, &shadow.buffer, 0, N as u64);
            }
            list.close(); host.execute(&[&list]);
            let fence: ID3D12Fence = host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            host.queue().Signal(&fence, 1).unwrap();
            fence.SetEventOnCompletion(1, HANDLE::default()).unwrap();
            assert_eq!(fence.GetCompletedValue(), 1);
            if let Some(slot) = slot { upq::give_back(slot); }
            let mut ptr = std::ptr::null_mut(); back.Map(0, None, Some(&mut ptr)).unwrap();
            let read = std::slice::from_raw_parts(ptr.cast::<u8>(), N*dirty.len());
            for (k,(_,ranges)) in dirty.iter().enumerate() {
                let mut expected = [0xA7;N];
                for &(a,b) in ranges { expected[a..b].copy_from_slice(&src[k][a..b]); }
                assert_eq!(&read[k*N..(k+1)*N], expected);
            }
            back.Unmap(0, None);
        }
        drop(own);
    }
}
