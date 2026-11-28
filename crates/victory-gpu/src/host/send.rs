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

/// Whether `card_before` overlaps `send` copies asynchronously and batches its
/// sync command list into the submission's `ExecuteCommandLists`
/// (`VICTORY_CARD_BEFORE_FAST=0`: original synchronous path).
pub(super) fn fast() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CARD_BEFORE_FAST").is_none_or(|v| v != "0"))
}

fn send_threads() -> usize {
    static N: OnceLock<usize> = OnceLock::new();
    *N.get_or_init(|| {
        std::env::var("VICTORY_SEND_THREADS")
            .ok()
            .and_then(|v| v.parse::<usize>().ok())
            .map_or(2, |n| n.clamp(1, 8))
    })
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
    // By doubles, so that the next of about this size finds it: what
    // submissions send differs from frame to frame.
    let size = size.max(8 << 20).next_power_of_two();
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
    let mut spare = SPARE.lock().unwrap_or_else(|e| e.into_inner());
    spare.push(memory);
    spare.sort_by_key(|m| std::cmp::Reverse(m.size));
    while spare.iter().map(|m| m.size).sum::<u64>() > kept() {
        spare.remove(0);
    }
}

/// Since the last frame-rate line: bytes copied, runs copied, words stored,
/// microseconds of taking them out of the CPU sides.
pub(super) static STATS: [std::sync::atomic::AtomicU64; 4] = [const { std::sync::atomic::AtomicU64::new(0) }; 4];

/// One copy's sends: ranges copied (offset in the copy, in the memory,
/// bytes), and its pairs (where in the memory, how many).
struct Copy {
    runs: Vec<(usize, u64, usize)>,
    pairs: (u64, u32),
}

/// Where a submission's bytes are taken to.
pub(super) struct Own {
    memory: Memory,
    copies: Vec<Copy>,
}

/// Runs whose pairs are one piece of work.
const RUNS_AT_A_TIME: usize = 4096;

/// Target copy bytes per async worker chunk.
const COPY_CHUNK: usize = 256 << 10;
/// Target scatter words per async worker chunk.
const SCATTER_WORDS_CHUNK: usize = 2048;
/// Below both thresholds, execute inline to avoid waking workers.
const INLINE_COPY_BYTES: u64 = 32 << 10;
const INLINE_SCATTER_WORDS: u64 = 512;

enum SendChunk {
    Copies {
        start: usize,
        end: usize,
    },
    Scatter {
        from: usize,
        to: usize,
        start: usize,
        end: usize,
    },
}

struct SendBatch {
    _shadows: Vec<std::sync::Arc<Shadow>>,
    moves: Vec<(usize, usize, usize)>,
    scatters: Vec<(u32, u32)>,
    chunks: Vec<SendChunk>,
}

impl SendBatch {
    /// # Safety
    /// Every `(src, dst, len)` and scatter range referenced by `chunk` must
    /// point to live, disjoint memory that outlives execution of this batch.
    unsafe fn run_chunk(&self, chunk: &SendChunk) {
        match *chunk {
            SendChunk::Copies { start, end } => {
                for &(src, dst, len) in &self.moves[start..end] {
                    // SAFETY: caller's contract.
                    unsafe { std::ptr::copy_nonoverlapping(src as *const u8, dst as *mut u8, len) };
                }
            }
            SendChunk::Scatter { from, to, start, end } => {
                let mut out = to as *mut [u32; 2];
                for &(a, b) in &self.scatters[start..end] {
                    for offset in (a..b).step_by(4) {
                        // SAFETY: caller's contract; `a` and `b` are 4-byte aligned.
                        unsafe {
                            let word = ((from + offset as usize) as *const u32).read_unaligned();
                            out.write([offset, word]);
                            out = out.add(1);
                        }
                    }
                }
            }
        }
    }

    /// # Safety
    /// Same contract as [`Self::run_chunk`] for every chunk in this batch.
    unsafe fn run_inline(&self) {
        if self.chunks.is_empty() {
            return;
        }
        for chunk in &self.chunks {
            // SAFETY: caller's contract.
            unsafe { self.run_chunk(chunk) };
        }
        flush_wc();
    }
}

#[inline]
fn flush_wc() {
    // Flush this core's write-combining fill buffers before signaling completion.
    #[cfg(target_arch = "x86_64")]
    unsafe {
        std::arch::x86_64::_mm_sfence();
    }
}

struct SendJob {
    batch: SendBatch,
    next: std::sync::atomic::AtomicUsize,
    remaining: std::sync::atomic::AtomicUsize,
    done: (Mutex<bool>, std::sync::Condvar),
}

impl SendJob {
    fn new(batch: SendBatch) -> std::sync::Arc<Self> {
        let len = batch.chunks.len();
        std::sync::Arc::new(Self {
            batch,
            next: std::sync::atomic::AtomicUsize::new(0),
            remaining: std::sync::atomic::AtomicUsize::new(len),
            done: (Mutex::new(len == 0), std::sync::Condvar::new()),
        })
    }

    fn help(&self) {
        let mut ran = 0usize;
        loop {
            let i = self.next.fetch_add(1, Ordering::Relaxed);
            let Some(chunk) = self.batch.chunks.get(i) else {
                break;
            };
            // SAFETY: chunk ranges are disjoint slices of live `shadow.data`
            // and `memory.data` pinned until `Pending::finish` / `Drop`.
            unsafe { self.batch.run_chunk(chunk) };
            ran += 1;
        }
        if ran > 0 {
            flush_wc();
            if self.remaining.fetch_sub(ran, Ordering::Release) == ran {
                let mut done = self.done.0.lock().unwrap_or_else(|e| e.into_inner());
                *done = true;
                self.done.1.notify_all();
            }
        }
    }
}

struct PoolState {
    epoch: u64,
    job: Option<std::sync::Arc<SendJob>>,
}

struct SendPoolInner {
    state: Mutex<PoolState>,
    cv: std::sync::Condvar,
}

fn send_pool() -> &'static std::sync::Arc<SendPoolInner> {
    static POOL: OnceLock<std::sync::Arc<SendPoolInner>> = OnceLock::new();
    POOL.get_or_init(|| {
        let inner = std::sync::Arc::new(SendPoolInner {
            state: Mutex::new(PoolState { epoch: 0, job: None }),
            cv: std::sync::Condvar::new(),
        });
        let count = send_threads();
        for i in 0..count {
            let shared = inner.clone();
            let _ = std::thread::Builder::new()
                .name(format!("victory-send-{i}"))
                .spawn(move || {
                    let mut seen = 0u64;
                    loop {
                        let job = {
                            let mut st = shared.state.lock().unwrap_or_else(|e| e.into_inner());
                            while st.epoch == seen {
                                st = shared.cv.wait(st).unwrap_or_else(|e| e.into_inner());
                            }
                            seen = st.epoch;
                            st.job.clone()
                        };
                        if let Some(job) = job {
                            job.help();
                        }
                    }
                });
        }
        inner
    })
}

fn dispatch_batch(batch: SendBatch) -> Pending {
    if batch.chunks.is_empty() {
        return Pending { job: None };
    }
    let n = batch.chunks.len();
    let job = SendJob::new(batch);
    let pool = send_pool();
    {
        let mut st = pool.state.lock().unwrap_or_else(|e| e.into_inner());
        st.epoch = st.epoch.wrapping_add(1);
        st.job = Some(job.clone());
    }
    if n == 1 {
        pool.cv.notify_one();
    } else {
        pool.cv.notify_all();
    }
    Pending { job: Some(job) }
}

/// In-flight async copy/scatter filling a submission's `send::Memory`.
/// Must be finished (or dropped) before `shadow.data` is mutated by
/// `placed_copy` or `memory.buffer` is read by `ExecuteCommandLists`.
pub(super) struct Pending {
    job: Option<std::sync::Arc<SendJob>>,
}

impl Pending {
    pub(super) fn finish(&mut self) {
        let Some(job) = self.job.take() else {
            return;
        };
        if job.remaining.load(Ordering::Acquire) == 0 {
            return;
        }
        job.help();
        for _ in 0..128 {
            if job.remaining.load(Ordering::Acquire) == 0 {
                return;
            }
            std::hint::spin_loop();
        }
        let mut done = job.done.0.lock().unwrap_or_else(|e| e.into_inner());
        while !*done {
            done = job.done.1.wait(done).unwrap_or_else(|e| e.into_inner());
        }
        let _ = job.remaining.load(Ordering::Acquire);
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.finish();
    }
}

/// Plans `dirty`'s sends and kicks off copying/scattering into the
/// submission's upload memory asynchronously on `victory-send` workers.
pub(super) fn begin(host: &Host, dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)]) -> Option<(Own, Pending)> {
    let began = std::time::Instant::now();
    pass(host)?;
    let mut at = 0u64;
    let mut copies = Vec::with_capacity(dirty.len());
    let mut short_ranges: Vec<(u32, u32)> = Vec::new();
    let mut short_spans: Vec<(usize, usize)> = Vec::with_capacity(dirty.len());
    let mut move_bytes = 0u64;
    let mut move_count = 0u64;
    let mut total_words = 0u64;
    for (_, ranges) in dirty {
        let mut runs = Vec::new();
        let s_start = short_ranges.len();
        let mut words = 0usize;
        for &(a, b) in ranges {
            let len = b - a;
            if short(a, len) {
                short_ranges.push((a as u32, b as u32));
                words += len / 4;
            } else {
                runs.push((a, at, len));
                at += (len as u64).next_multiple_of(16);
                move_bytes += len as u64;
                move_count += 1;
            }
        }
        short_spans.push((s_start, short_ranges.len()));
        copies.push(Copy { runs, pairs: (at, words as u32) });
        at += (words as u64 * 8).next_multiple_of(16);
        total_words += words as u64;
    }
    if at == 0 {
        return None;
    }
    let memory = memory(host, at)?;
    let mut shadows: Vec<std::sync::Arc<Shadow>> = Vec::with_capacity(dirty.len());
    let mut moves: Vec<(usize, usize, usize)> = Vec::with_capacity(move_count as usize);
    let mut chunks: Vec<SendChunk> = Vec::new();
    let mut batch_start = 0usize;
    let mut batch_bytes = 0usize;
    for (((shadow, _), copy), (s_start, s_end)) in dirty.iter().zip(&copies).zip(short_spans) {
        if copy.runs.is_empty() && s_start == s_end {
            continue;
        }
        shadows.push(shadow.clone());
        let from = shadow.card_data() as usize;
        for &(a, to, n) in &copy.runs {
            let mut src = from + a;
            let mut dst = memory.data + to as usize;
            let mut rem = n;
            while rem > 0 {
                let take = if batch_bytes > 0 && batch_bytes + rem > COPY_CHUNK {
                    rem.min(COPY_CHUNK - batch_bytes)
                } else {
                    rem.min(COPY_CHUNK)
                };
                moves.push((src, dst, take));
                batch_bytes += take;
                src += take;
                dst += take;
                rem -= take;
                if batch_bytes >= COPY_CHUNK {
                    chunks.push(SendChunk::Copies {
                        start: batch_start,
                        end: moves.len(),
                    });
                    batch_start = moves.len();
                    batch_bytes = 0;
                }
            }
        }
        if s_start < s_end {
            let mut dst = memory.data + copy.pairs.0 as usize;
            let mut sc_start = s_start;
            let mut sc_words = 0usize;
            let mut sc_start_dst = dst;
            for (idx, &(a, b)) in short_ranges[s_start..s_end].iter().enumerate() {
                let w = ((b - a) / 4) as usize;
                sc_words += w;
                dst += w * 8;
                if sc_words >= SCATTER_WORDS_CHUNK {
                    let sc_end = s_start + idx + 1;
                    chunks.push(SendChunk::Scatter {
                        from,
                        to: sc_start_dst,
                        start: sc_start,
                        end: sc_end,
                    });
                    sc_start = sc_end;
                    sc_words = 0;
                    sc_start_dst = dst;
                }
            }
            if sc_start < s_end {
                chunks.push(SendChunk::Scatter {
                    from,
                    to: sc_start_dst,
                    start: sc_start,
                    end: s_end,
                });
            }
        }
    }
    if batch_start < moves.len() {
        chunks.push(SendChunk::Copies {
            start: batch_start,
            end: moves.len(),
        });
    }
    let batch = SendBatch {
        _shadows: shadows,
        moves,
        scatters: short_ranges,
        chunks,
    };
    STATS[0].fetch_add(move_bytes, Ordering::Relaxed);
    STATS[1].fetch_add(move_count, Ordering::Relaxed);
    STATS[2].fetch_add(total_words, Ordering::Relaxed);
    let pending = if move_bytes < INLINE_COPY_BYTES && total_words < INLINE_SCATTER_WORDS {
        // SAFETY: ranges lie inside live `shadow.data` and `memory.data`.
        unsafe { batch.run_inline() };
        Pending { job: None }
    } else {
        dispatch_batch(batch)
    };
    STATS[3].fetch_add(began.elapsed().as_micros() as u64, Ordering::Relaxed);
    Some((Own { memory, copies }, pending))
}

/// Takes what `dirty` sends up out of the CPU sides.
pub(super) fn take(host: &Host, dirty: &[(std::sync::Arc<Shadow>, Vec<(usize, usize)>)]) -> Option<Own> {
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
        copies.push(Copy { runs, pairs: (at, words as u32) });
        at += (words as u64 * 8).next_multiple_of(16);
    }
    if at == 0 {
        return None;
    }
    let memory = memory(host, at)?;
    let mut moves: Vec<(usize, usize, usize)> = Vec::new();
    let mut work: Vec<(usize, &[(usize, usize)], usize)> = Vec::new();
    for ((shadow, ranges), copy) in dirty.iter().zip(&copies) {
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
                unsafe { list.CopyBufferRegion(&shadow.buffer, a as u64, &self.memory.buffer, from, n as u64) };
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
                list.SetComputeRootShaderResourceView(1, self.memory.buffer.GetGPUVirtualAddress());
                for ((shadow, _), copy) in dirty.iter().zip(&self.copies).filter(|(_, c)| c.pairs.1 > 0) {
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
    pub(super) fn memory(self) -> Memory {
        self.memory
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn async_send_pool_copies_and_scatters_exact_bytes() {
        let len = (COPY_CHUNK * 3) + 1234;
        let src_a: Vec<u8> = (0..len).map(|i| (i.wrapping_mul(37).wrapping_add(11) & 0xff) as u8).collect();
        let src_b: Vec<u8> = (0..8192usize).map(|i| (i.wrapping_mul(19).wrapping_add(7) & 0xff) as u8).collect();
        let mut dst = vec![0u8; len];

        // Pack multiple small moves in chunk 0, then single-move chunks and a partial tail.
        let mut moves = Vec::new();
        let mut chunks = Vec::new();
        let mut at = 0usize;
        for part in [300usize, 700, 1024] {
            moves.push((src_a.as_ptr() as usize + at, dst.as_mut_ptr() as usize + at, part));
            at += part;
        }
        chunks.push(SendChunk::Copies { start: 0, end: moves.len() });
        while at < len {
            let start = moves.len();
            let n = COPY_CHUNK.min(len - at);
            moves.push((src_a.as_ptr() as usize + at, dst.as_mut_ptr() as usize + at, n));
            chunks.push(SendChunk::Copies { start, end: moves.len() });
            at += n;
        }

        // Flatten scatter ranges from two distinct sources into one Vec and split across 3 chunks.
        let scatters = vec![
            (0u32, 64u32),
            (1024u32, 1088u32),
            (4096u32, 4112u32),
            (16u32, 48u32),
            (512u32, 576u32),
        ];
        let words_of = |slice: &[(u32, u32)]| -> usize {
            slice.iter().map(|&(a, b)| ((b - a) / 4) as usize).sum()
        };
        let w0 = words_of(&scatters[0..2]);
        let w1 = words_of(&scatters[2..3]);
        let w2 = words_of(&scatters[3..5]);
        let mut pairs = vec![[0u32; 2]; w0 + w1 + w2];
        chunks.push(SendChunk::Scatter {
            from: src_a.as_ptr() as usize,
            to: pairs.as_mut_ptr() as usize,
            start: 0,
            end: 2,
        });
        chunks.push(SendChunk::Scatter {
            from: src_a.as_ptr() as usize,
            to: pairs.as_mut_ptr() as usize + w0 * 8,
            start: 2,
            end: 3,
        });
        chunks.push(SendChunk::Scatter {
            from: src_b.as_ptr() as usize,
            to: pairs.as_mut_ptr() as usize + (w0 + w1) * 8,
            start: 3,
            end: 5,
        });

        let mut pending = dispatch_batch(SendBatch {
            _shadows: Vec::new(),
            moves,
            scatters: scatters.clone(),
            chunks,
        });
        pending.finish();
        assert_eq!(dst, src_a);

        let mut idx = 0usize;
        for &(a, b) in &scatters[0..3] {
            for off in (a..b).step_by(4) {
                let expected = u32::from_le_bytes(src_a[off as usize..off as usize + 4].try_into().unwrap());
                assert_eq!(pairs[idx], [off, expected]);
                idx += 1;
            }
        }
        for &(a, b) in &scatters[3..5] {
            for off in (a..b).step_by(4) {
                let expected = u32::from_le_bytes(src_b[off as usize..off as usize + 4].try_into().unwrap());
                assert_eq!(pairs[idx], [off, expected]);
                idx += 1;
            }
        }
        assert_eq!(idx, pairs.len());
    }

    #[test]
    fn pending_drop_completes_before_buffers_drop() {
        let len = COPY_CHUNK * 2;
        let src: Vec<u8> = (0..len).map(|i| (i ^ 0x5a) as u8).collect();
        let mut dst = vec![0u8; len];
        let moves = vec![
            (src.as_ptr() as usize, dst.as_mut_ptr() as usize, COPY_CHUNK),
            (
                src.as_ptr() as usize + COPY_CHUNK,
                dst.as_mut_ptr() as usize + COPY_CHUNK,
                COPY_CHUNK,
            ),
        ];
        let chunks = vec![
            SendChunk::Copies { start: 0, end: 1 },
            SendChunk::Copies { start: 1, end: 2 },
        ];
        {
            let _pending = dispatch_batch(SendBatch {
                _shadows: Vec::new(),
                moves,
                scatters: Vec::new(),
                chunks,
            });
        }
        assert_eq!(dst, src);
    }

    #[test]
    fn flattened_batch_inline_and_empty_boundaries() {
        let mut empty = dispatch_batch(SendBatch {
            _shadows: Vec::new(),
            moves: Vec::new(),
            scatters: Vec::new(),
            chunks: Vec::new(),
        });
        empty.finish();

        let src: Vec<u8> = (0..1024usize).map(|i| (i.wrapping_mul(29) & 0xff) as u8).collect();
        let mut dst = vec![0u8; 1024];
        let moves = vec![
            (src.as_ptr() as usize, dst.as_mut_ptr() as usize, 256),
            (src.as_ptr() as usize + 256, dst.as_mut_ptr() as usize + 256, 512),
            (src.as_ptr() as usize + 768, dst.as_mut_ptr() as usize + 768, 256),
        ];
        let scatters = vec![(0u32, 16u32), (128u32, 144u32), (512u32, 520u32)];
        let mut pairs = vec![[0u32; 2]; 10];
        let batch = SendBatch {
            _shadows: Vec::new(),
            moves,
            scatters: scatters.clone(),
            chunks: vec![
                SendChunk::Copies { start: 0, end: 2 },
                SendChunk::Copies { start: 2, end: 3 },
                SendChunk::Scatter {
                    from: src.as_ptr() as usize,
                    to: pairs.as_mut_ptr() as usize,
                    start: 0,
                    end: 1,
                },
                SendChunk::Scatter {
                    from: src.as_ptr() as usize,
                    to: pairs.as_mut_ptr() as usize + 4 * 8,
                    start: 1,
                    end: 3,
                },
            ],
        };
        // SAFETY: `src`, `dst`, and `pairs` are live and disjoint.
        unsafe { batch.run_inline() };
        assert_eq!(dst, src);

        let mut idx = 0usize;
        for (a, b) in scatters {
            for off in (a..b).step_by(4) {
                let expected = u32::from_le_bytes(src[off as usize..off as usize + 4].try_into().unwrap());
                assert_eq!(pairs[idx], [off, expected]);
                idx += 1;
            }
        }
        assert_eq!(idx, pairs.len());
    }
}
