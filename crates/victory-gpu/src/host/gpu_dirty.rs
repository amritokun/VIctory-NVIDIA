//! Finding what shaders changed in host copies in the PC's memory with a
//! compute pass on the card (`VICTORY_GPU_DIRTY=1`; off by default, read
//! once at start, F1 "GPU CHANGE DETECTION (RESTART)"). After the "GPU-side
//! dirty bitmap" of upstream issue 756 (shiman1901's RFC, "benchmarked
//! GPU-Side Dirty Bitmap (slot 251)"); no code of the issue is used, it
//! posted none as a patch.
//!
//! # What of the submitting thread's time is "finding what changed"
//!
//! Measured in play on an RTX 5090 with a Ryzen 7 5800X3D (about 10 fps,
//! bound by the CPU, the card about half busy; 2026-11-29, release build of
//! `special-next` 6532df46), the submitting thread's frame of 54 ms:
//! 4.4 ms asking the write watch, 5.1 ms putting the title's bytes under
//! flights' writes, 26.5 ms in the lists' steps, of them 15.5 ms refreshes
//! in 46 flushes of 6,963 refreshes (5,891 known to copy nothing), 8.4 ms
//! for copies in the card's memory, 4.7 ms planning steps done on the card.
//! Read against the code, none of the 15.5 ms is a compare the card could
//! take over:
//!
//! - **Sifting** the refreshes known to copy nothing (`Batch::flush_all`,
//!   `Shadow::nothing_new`, `nothing_new_all`) reads the copies' notes of
//!   when each 64 KiB page was taken (`Shadow::copied`, `ranged`) against the
//!   journal of the write watch (`crate::watch`): no byte of title memory or
//!   of a copy is read. On a Ryzen 9 7900 with an RTX 4070 that was 1.2 ms
//!   of ~12 ms of refreshes for ~9,500 sifted out (m335671 in issue 756,
//!   `829188e`, diagnostics build). Here 5,891 of 6,963 are sifted.
//! - **Asking** (`watch::ask_ahead`, `ask_once`, `kernel_written`): the
//!   kernel's dirty bit per 4 KiB page (`GetWriteWatch`), and the read-only
//!   guards of view memory. That is the 4.4 ms of the write watch and part
//!   of the flushes' time. The bit is set by the processor's page tables on
//!   any write, also of the same value; nothing compares bytes, and it is
//!   exact where a compare cannot be (a value written over the same value).
//! - **Copying** what was written (`Shadow::update_free` → `copy_stale` →
//!   `take` → `copy`, `copy_mapped`): the bulk. Title memory is process
//!   memory the card cannot read ("title buffers are title memory, which
//!   the host GPU cannot read", `crate::shadow`), so its bytes must be read
//!   by the CPU before anything on the card could compare them; the read
//!   is the cost (m335671's diagnostics run: ~8 of ~12 ms copying the
//!   ~1,200 refreshes that copy something, 49 MB a frame).
//! - The only byte compares inside a refresh are `Shadow::take_landed`
//!   (`VICTORY_LAND_ECHO`, on: 4 KiB that a landing wrote, title memory
//!   against the copy's CPU side) and `word_runs_and_update` for copies with
//!   `changes_only` or `VICTORY_SEND_CHANGED`. Both compare title memory
//!   the CPU has just read; on the card they would need it sent up first,
//!   which is what they save.
//!
//! The 5.1 ms under flights' writes (`Shadow::merge_under_writes`) compare
//! title memory with the copy's reference, the same case. So for title
//! writes the card has nothing to look at, and this switch does not touch
//! the refreshes, the write watch or the merge under writes.
//!
//! What the card can look at is its own side: what *shaders* wrote. For a
//! copy with a side in the card's memory that is done there already, the
//! hash pass `CARD_COMPARE` (`host.rs`), one group of 64 threads per 64 KiB
//! piece, and only the pieces that differ are fetched. A copy in the PC's
//! memory alone (no room on the card, under `card_limits`' floor, a window
//! outside buffers) has the CPU keep a snapshot of every declared range
//! before the submission (`Shadow::writing`, `take_snapshots`) and compare
//! the whole range with it after the flight (`find_all`, or
//! `Shadow::differing`), on the threads that land flights, or on the
//! submitting thread when it waits: "shader writes looked for on the CPU
//! per frame" on the frame line says how many MB. On this RTX 5090 (budget
//! over 20 GiB: copies from 1 MiB go to the card, and the launchers lower
//! that to 64 KiB) few copies are left in the PC's memory, so this is
//! expected to save little there; on 12 GB cards the issue counted
//! 150-200 MB a frame compared (`copying back 0.9 MB` costing 10 ms on
//! m335671's RTX 4070). Not measured in play with this switch yet.
//!
//! # What is done
//!
//! For a submission that is not published (`split_send` sends published ones
//! from another thread: they keep the CPU's compare), every copy in the PC's
//! memory with declared shader writes of at least [`MIN_BYTES`] in all gets
//! two passes of [`GPU_DIRTY`] on the card: one in front of the submission's
//! lists, in a queue call of its own ([`send_pre`] says why), that hashes each 64 KiB piece of
//! its declared ranges (as `CARD_COMPARE` hashes, 64 threads a piece), and
//! one behind them, in a queue call of its own too ([`send_post`]), before
//! the flight's signal, that hashes the pieces again and sets a bit for each
//! piece whose hash changed: one bit per piece in memory the CPU maps, 348
//! bytes for the 174 MB heap. When the flight has landed, the CPU compares
//! with the snapshot only the pieces with their bit set ([`find`],
//! `crate::shadow::find_where`), byte by byte as before, and merges what
//! differs as before. The snapshot stays: it is what the merge compares
//! against (which bytes are the card's, which the title's), and what
//! `merge_under_writes` puts the title's bytes into; dropping it, as the
//! issue's figures for "eliminates the 174 MiB snapshot" assume, would need
//! the card to keep it and would turn the merge under writes into a settle.
//!
//! # Why no write is lost
//!
//! - A piece counts as unchanged only if, for every flight landing in the
//!   group that declared a range in it, that flight's two passes covered it
//!   and found the same hash ([`Cover`]). A flight without passes (too small,
//!   published, no memory) has its pieces compared on the CPU, as before.
//! - Every shader write of a declared range is made by a list of one flight,
//!   and that flight's lists lie on the one queue between its two passes
//!   (the steps done on the card, `card_steps`, are one of those lists). The
//!   first pass is a queue call of its own and ends in a UAV barrier, so the
//!   title's first write is not overlapped with its reads ([`send_pre`]);
//!   the second is a call of its own behind the lists and begins with one.
//!   Writes of earlier flights are behind their own second pass, which comes
//!   before this one's first; later flights' writes are theirs to find when
//!   they land, and land after this one, before the title is told of them.
//! - The CPU writes a copy in a declared range only under the snapshot's
//!   lock and into both alike (`merge_under_writes`): such a piece may come
//!   out flagged (a false alarm, compared and found the same), never the
//!   other way, unless it changed back to the very bytes the first pass saw.
//! - Hashes are 128 bits a piece; a change that keeps all four words, like
//!   the card's own compare, is what is not caught. Writes outside declared
//!   ranges are not caught either, as with copies on the card (`cards`).
//! - A piece found differing at a landing whose merge does not take (title
//!   memory not there) is compared again at every later landing that looks
//!   at it, flagged or not, until found the same ([`OWED`]): as the CPU's way
//!   finds it again then.
//! - Missing bits, or a bit past them, count as changed: compared on the CPU.
//! - Each plan has its own hashes and bits, from a pool, given back only when
//!   its flight has landed (the plan is dropped after its results are read).
//!
//! The bits come with the flight: nothing is waited for on their account.
//! The card's time of the two passes is in the card meter's "compare lists".

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use windows::Win32::Graphics::Direct3D12::*;
use windows::core::Interface;

use super::{Declared, Host, Prelude};
use crate::shadow::Shadow;

/// The unit compared: 64 KiB of title memory, cut where title memory's 64 KiB
/// blocks are, as `find_all` and `CARD_COMPARE` cut.
const PIECE: usize = 64 << 10;

/// The fewest declared bytes of one copy that get passes on the card: under
/// this the CPU compares, as before. A pass costs what one piece costs
/// however few pieces it has, plus two dispatches and their constants, and
/// the CPU's compare of small ranges is short: issue 756's bench (RTX 3060,
/// 8-thread AVX2) compared 174 MiB in 8.2-8.5 ms, some 20 GB/s, so a MiB is
/// tens of microseconds. shortcut: the line is that estimate, not measured
/// in play; the frame line's "copies under 1 MiB" says how much it leaves.
const MIN_BYTES: usize = 1 << 20;

/// The most pieces of one plan (bits for 64 GiB of declared ranges).
const MOST_PIECES: u32 = 1 << 20;

/// The largest copy's buffer the shader can address: its offsets are 32
/// bits, and the last piece's end must not wrap.
const MOST_SIZE: u64 = (1 << 32) - 2 * PIECE as u64;

/// Whether the switch is on (`VICTORY_GPU_DIRTY=1`).
pub(super) fn on() -> bool {
    crate::asked_for!("VICTORY_GPU_DIRTY")
}

/// The two passes. In front of the lists (`compare` 0) a piece's hash is
/// stored at its place among the plan's; behind them (`compare` 1) it is
/// made again and, where it is not the stored one, the piece's bit is set.
/// The hash is `CARD_COMPARE`'s: 64 threads walk a piece side by side, each
/// every 64th 16 bytes, and one of them hashes their 64 hashes.
pub(crate) const GPU_DIRTY: &str = r#"
#define RS "RootConstants(num32BitConstants=6, b0), SRV(t0), UAV(u0), UAV(u1)"
cbuffer Span : register(b0) {
    uint first;    // the span's first piece of the copy
    uint skew;     // where the copy starts in its piece 0
    uint size;     // the bytes of the copy's buffer that may be read (a multiple of 16)
    uint pieces;
    uint base;     // the span's first piece among the plan's
    uint compare;  // 0: hashes stored; 1: compared, a bit set where one differs
};
ByteAddressBuffer now : register(t0);
RWByteAddressBuffer hashes : register(u0);
RWByteAddressBuffer bits : register(u1);
groupshared uint4 parts[64];
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 id : SV_GroupID, uint thread : SV_GroupIndex) {
    uint piece = first + id.x;
    uint lo = piece * 65536u;
    lo = lo > skew ? lo - skew : 0u;
    uint hi = min((piece + 1u) * 65536u - skew, size);
    lo = lo & ~15u;
    hi = (hi + 15u) & ~15u;
    uint4 h = uint4(0x9E3779B9u, 0x85EBCA6Bu, 0xC2B2AE35u, 0x27D4EB2Fu) + thread;
    uint at = lo + thread * 16u;
    [loop]
    for (; at + 7168u < hi; at += 8192u) {
        uint4 v0 = now.Load4(at + 0u);
        uint4 v1 = now.Load4(at + 1024u);
        uint4 v2 = now.Load4(at + 2048u);
        uint4 v3 = now.Load4(at + 3072u);
        uint4 v4 = now.Load4(at + 4096u);
        uint4 v5 = now.Load4(at + 5120u);
        uint4 v6 = now.Load4(at + 6144u);
        uint4 v7 = now.Load4(at + 7168u);
        h = (h ^ v0) * uint4(0x01000193u, 0x9E3779B1u, 0x85EBCA77u, 0xC2B2AE3Du);
        h = h.yzwx ^ (h >> 15);
        h = (h ^ v1) * uint4(0x01000193u, 0x9E3779B1u, 0x85EBCA77u, 0xC2B2AE3Du);
        h = h.yzwx ^ (h >> 15);
        h = (h ^ v2) * uint4(0x01000193u, 0x9E3779B1u, 0x85EBCA77u, 0xC2B2AE3Du);
        h = h.yzwx ^ (h >> 15);
        h = (h ^ v3) * uint4(0x01000193u, 0x9E3779B1u, 0x85EBCA77u, 0xC2B2AE3Du);
        h = h.yzwx ^ (h >> 15);
        h = (h ^ v4) * uint4(0x01000193u, 0x9E3779B1u, 0x85EBCA77u, 0xC2B2AE3Du);
        h = h.yzwx ^ (h >> 15);
        h = (h ^ v5) * uint4(0x01000193u, 0x9E3779B1u, 0x85EBCA77u, 0xC2B2AE3Du);
        h = h.yzwx ^ (h >> 15);
        h = (h ^ v6) * uint4(0x01000193u, 0x9E3779B1u, 0x85EBCA77u, 0xC2B2AE3Du);
        h = h.yzwx ^ (h >> 15);
        h = (h ^ v7) * uint4(0x01000193u, 0x9E3779B1u, 0x85EBCA77u, 0xC2B2AE3Du);
        h = h.yzwx ^ (h >> 15);
    }
    [loop]
    for (; at < hi; at += 1024u) {
        h = (h ^ now.Load4(at)) * uint4(0x01000193u, 0x9E3779B1u, 0x85EBCA77u, 0xC2B2AE3Du);
        h = h.yzwx ^ (h >> 15);
    }
    parts[thread] = h;
    GroupMemoryBarrierWithGroupSync();
    if (thread != 0u) return;
    h = parts[0];
    [loop]
    for (uint i = 1u; i < 64u; ++i) {
        h = (h ^ parts[i]) * uint4(0x01000193u, 0x9E3779B1u, 0x85EBCA77u, 0xC2B2AE3Du);
        h = h.yzwx ^ (h >> 15);
    }
    uint local = base + id.x;
    if (compare == 0u) {
        hashes.Store4(local * 16u, h);
    } else if (any(h != hashes.Load4(local * 16u))) {
        uint was;
        bits.InterlockedOr((local >> 5u) * 4u, 1u << (local & 31u), was);
    }
}
"#;

/// Since the last frame-rate line: plans made; copies and declared bytes
/// they covered; pieces dispatched; pieces found changed; bytes the CPU
/// would have compared at landings with a plan, and bytes it compared;
/// nanoseconds comparing those, recording the passes, and reading the bits;
/// copies left to the CPU as too small; submissions left to it otherwise
/// (published, no pipeline, no memory, too many pieces).
static STATS: [AtomicU64; 12] = [const { AtomicU64::new(0) }; 12];

/// Pieces `[first, first + pieces)` of the copy (numbered from its first 64
/// KiB block of title memory) that hold `[from, to)` of title memory, for a
/// copy starting at `start`; `None` for an empty range or one before it.
pub(crate) fn pieces_of(start: usize, from: usize, to: usize) -> Option<(u32, u32)> {
    if from >= to || from < start {
        return None;
    }
    let base = start / PIECE;
    let first = from / PIECE - base;
    let last = (to - 1) / PIECE - base;
    Some((u32::try_from(first).ok()?, u32::try_from(last - first + 1).ok()?))
}

/// `ranges` sorted and joined where they overlap or touch.
fn joined(ranges: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut sorted: Vec<(usize, usize)> = ranges.iter().copied().filter(|r| r.0 < r.1).collect();
    sorted.sort_unstable();
    let mut out: Vec<(usize, usize)> = Vec::with_capacity(sorted.len());
    for (from, to) in sorted {
        match out.last_mut() {
            Some(last) if from <= last.1 => last.1 = last.1.max(to),
            _ => out.push((from, to)),
        }
    }
    out
}

/// One span of a copy's pieces in a plan: the copy's first piece of it, how
/// many, and the first one's place among the plan's (its bit).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Span {
    first: u32,
    pieces: u32,
    at: u32,
}

/// What a plan covers of one copy: its number, its first 64 KiB block of
/// title memory, its spans in order.
#[derive(Debug)]
struct Covered {
    id: u64,
    base: usize,
    spans: Vec<Span>,
}

impl Covered {
    /// The place among the plan's of the piece in title block `block`, if a
    /// span holds it.
    fn place(&self, block: usize) -> Option<u32> {
        let piece = u32::try_from(block.checked_sub(self.base)?).ok()?;
        let i = self.spans.partition_point(|s| s.first + s.pieces <= piece);
        let s = self.spans.get(i).filter(|s| s.first <= piece)?;
        Some(s.at + (piece - s.first))
    }
}

/// Whether bit `at` of `bits` is set; a bit past the end counts as set (the
/// piece is compared on the CPU), never as found the same.
fn bit(bits: &[u32], at: u32) -> bool {
    bits.get(at as usize / 32).is_none_or(|w| w >> (at % 32) & 1 != 0)
}

/// The copies of `back` (each with its declared ranges) that get passes, and
/// the pieces of all of them: (copy, buffer bytes the shader may read,
/// first title block, spans). Copies on the card, in place, too big for the
/// shader, or with fewer than [`MIN_BYTES`] declared are left to the CPU
/// (counted as small when it was their size).
fn chosen(back: &[Declared], min: usize) -> (Vec<(&Arc<Shadow>, u32, Covered)>, u32) {
    let mut out = Vec::new();
    let mut at = 0u32;
    for (shadow, ranges) in back {
        if shadow.carded() || shadow.in_place() {
            continue;
        }
        let (start, len) = shadow.span();
        let (start, end) = (start as usize, (start + len) as usize);
        let spans: Vec<(usize, usize)> =
            joined(ranges).into_iter().map(|(a, b)| (a.max(start), b.min(end))).filter(|r| r.0 < r.1).collect();
        let bytes: usize = spans.iter().map(|r| r.1 - r.0).sum();
        if bytes < min {
            if bytes > 0 {
                STATS[10].fetch_add(1, Relaxed);
            }
            continue;
        }
        // The copy's bytes, read in 16 at a time: the buffer must hold the
        // last 16 whole (else the CPU compares, as before), and nothing past
        // the copy is hashed.
        let size = len.next_multiple_of(16);
        if size > MOST_SIZE || shadow.width() < size {
            continue;
        }
        let mut covered = Covered { id: shadow.id(), base: start / PIECE, spans: Vec::new() };
        for (from, to) in spans {
            let Some((first, pieces)) = pieces_of(start, from, to) else {
                continue;
            };
            // Joined ranges can share a piece where one ends and the next
            // begins: it is hashed twice, at two places, which is harmless.
            covered.spans.push(Span { first, pieces, at });
            at = at.saturating_add(pieces);
        }
        if !covered.spans.is_empty() {
            out.push((shadow, size as u32, covered));
        }
    }
    (out, at)
}

/// What a submission's passes are, until its flight has landed.
pub(crate) struct Plan {
    copies: Vec<Covered>,
    /// The pass in front of the lists, and the one behind them.
    pub(super) pre: ID3D12CommandList,
    pub(super) post: ID3D12CommandList,
    /// Given back to [`POOL`] when the plan is dropped, after its flight.
    lists: Option<[Prelude; 2]>,
    hashes: Option<(ID3D12Resource, u64)>,
    /// The bits: buffer, its mapping, its bytes.
    bits: Option<(ID3D12Resource, usize, u64)>,
    pieces: u32,
}

// SAFETY: a plan is owned by one thread at a time (the submitting thread,
// then the flight that carries it to the thread that lands it) and is never
// shared: nothing of it is reached through a `&Plan` on two threads at once.
// Its mapping is a plain address of memory it owns, read only after the
// flight that wrote it has landed; the COM objects are only moved with it.
unsafe impl Send for Plan {}

impl Plan {
    /// The bits as the card left them, `None` without them (then nothing of
    /// the plan's counts as found the same). Called once the flight has
    /// landed.
    fn read_bits(&self) -> Option<Vec<u32>> {
        let (_, data, bytes) = self.bits.as_ref()?;
        let words = (self.pieces as usize).div_ceil(32);
        if (words * 4) as u64 > *bytes {
            return None;
        }
        // SAFETY: the mapping holds at least `words` dwords (checked), and
        // the card wrote them before the flight's fence.
        Some((0..words).map(|i| unsafe { (*data as *const u32).add(i).read_volatile() }).collect())
    }

    fn copy(&self, id: u64) -> Option<&Covered> {
        self.copies.iter().find(|c| c.id == id)
    }
}

impl Drop for Plan {
    fn drop(&mut self) {
        let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(lists) = self.lists.take() {
            for list in lists {
                if pool.lists.len() < KEPT {
                    pool.lists.push(list);
                }
            }
        }
        if let Some(h) = self.hashes.take()
            && pool.hashes.len() < KEPT
        {
            pool.hashes.push(h);
        }
        if let Some(b) = self.bits.take()
            && pool.bits.len() < KEPT
        {
            pool.bits.push(b);
        }
    }
}

/// How many of each kind the pool keeps.
const KEPT: usize = 32;

/// Lists, hashes and bits of plans whose flights have landed.
struct Pool {
    lists: Vec<Prelude>,
    hashes: Vec<(ID3D12Resource, u64)>,
    bits: Vec<(ID3D12Resource, usize, u64)>,
}

// SAFETY: the pool is reached only under `POOL`'s lock, which gives one
// thread at a time sole use of what it holds; nothing in it is in use on the
// card (plans give back only after their flight has landed).
unsafe impl Send for Pool {}

static POOL: Mutex<Pool> = Mutex::new(Pool { lists: Vec::new(), hashes: Vec::new(), bits: Vec::new() });

/// The smallest of `kept` of at least `bytes` (by `size`), taken out.
fn take_fitting<T>(kept: &mut Vec<T>, bytes: u64, size: impl Fn(&T) -> u64) -> Option<T> {
    let best = kept.iter().enumerate().filter(|(_, t)| size(t) >= bytes).min_by_key(|(_, t)| size(t)).map(|(i, _)| i)?;
    Some(kept.swap_remove(best))
}

/// The bytes a buffer of at least `bytes` is made with: a power of two, at
/// least 64 KiB, so that the pool's buffers fit the next plans.
fn rounded(bytes: u64) -> u64 {
    bytes.max(64 << 10).next_power_of_two()
}

/// The root signature and pipeline of [`GPU_DIRTY`], made once.
fn pipeline(host: &Host) -> Option<(&'static ID3D12RootSignature, &'static ID3D12PipelineState)> {
    struct Made(ID3D12RootSignature, ID3D12PipelineState);
    // SAFETY: made once inside the `OnceLock`, then only handed by reference
    // to `SetComputeRootSignature` and `SetPipelineState` while recording;
    // both objects are immutable once made, and nothing here changes them.
    unsafe impl Send for Made {}
    // SAFETY: as above.
    unsafe impl Sync for Made {}
    static MADE: OnceLock<Option<Made>> = OnceLock::new();
    MADE.get_or_init(|| {
        let made = (|| -> windows::core::Result<Made> {
            let code = crate::hlsl::compile_for("gpu change detection", GPU_DIRTY, "main", "cs_5_1")?;
            let bytes = code.as_slice();
            // SAFETY: the blob's own bytes; its root signature is inside it.
            unsafe {
                let root: ID3D12RootSignature = host.device.CreateRootSignature(0, bytes)?;
                let pso: ID3D12PipelineState = host.device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
                    ..Default::default()
                })?;
                Ok(Made(root, pso))
            }
        })();
        match made {
            Ok(made) => {
                tracing::info!("GPU change detection is on: shader writes to copies in the PC's memory are found on the card (VICTORY_GPU_DIRTY=1)");
                Some(made)
            }
            Err(e) => {
                tracing::warn!(error = %e, "GPU change detection could not be made: the CPU compares, as before (VICTORY_GPU_DIRTY)");
                None
            }
        }
    })
    .as_ref()
    .map(|m| (&m.0, &m.1))
}

/// A submission's passes for the ranges `back` its shaders may write (copies
/// and their declared ranges, as its copy-back will have them), or `None`
/// where the CPU compares everything, as before.
pub(super) fn plan(host: &Host, back: &[Declared]) -> Option<Plan> {
    let began = std::time::Instant::now();
    let made = make(host, back);
    STATS[8].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
    made
}

fn make(host: &Host, back: &[Declared]) -> Option<Plan> {
    let (copies, pieces) = chosen(back, MIN_BYTES);
    if pieces == 0 {
        return None;
    }
    let refused = || {
        STATS[11].fetch_add(1, Relaxed);
        None
    };
    if pieces > MOST_PIECES {
        return refused();
    }
    let Some((root, pso)) = pipeline(host) else {
        return refused();
    };
    let hash_bytes = rounded(u64::from(pieces) * 16);
    let bit_bytes = rounded(u64::from(pieces).div_ceil(32) * 4);
    let (lists, hashes, bits) = {
        let mut pool = POOL.lock().unwrap_or_else(|e| e.into_inner());
        let a = pool.lists.pop();
        let b = pool.lists.pop();
        let hashes = take_fitting(&mut pool.hashes, hash_bytes, |h| h.1);
        let bits = take_fitting(&mut pool.bits, bit_bytes, |b| b.2);
        (a.zip(b), hashes, bits)
    };
    let lists = lists.or_else(|| Some((host.make_prelude()?, host.make_prelude()?)));
    let hashes = hashes.or_else(|| Some((host.uav_buffer_now(hash_bytes)?, hash_bytes)));
    let bits = bits.or_else(|| host.shared_buffer_own(bit_bytes).map(|(b, data)| (b, data as usize, bit_bytes)));
    // (What could be had is let go: nothing of it is on the card.)
    let (Some(lists), Some(hashes), Some(bits)) = (lists, hashes, bits) else {
        return refused();
    };
    let (Ok(pre), Ok(post)) = (lists.0.1.cast::<ID3D12CommandList>(), lists.1.1.cast::<ID3D12CommandList>()) else {
        return refused();
    };
    // SAFETY: the mapping holds the bits' bytes; no flight uses the buffer
    // (it came from the pool, or was just made).
    unsafe { std::ptr::write_bytes(bits.1 as *mut u8, 0, u64::from(pieces).div_ceil(32) as usize * 4) };
    // SAFETY: live buffers.
    let (hashes_gpu, bits_gpu) = unsafe { (hashes.0.GetGPUVirtualAddress(), bits.0.GetGPUVirtualAddress()) };
    // From here on what the plan holds goes back to the pool when it is
    // dropped, also when a pass cannot be recorded.
    let mut plan = Plan { copies: Vec::new(), pre, post, lists: Some([lists.0, lists.1]), hashes: Some(hashes), bits: Some(bits), pieces };
    let Some([pre, post]) = &plan.lists else {
        return refused();
    };
    let passes: Vec<(u64, u32, u32, &Covered)> =
        copies.iter().map(|(shadow, size, covered)| (shadow.buffer_gpu(), *size, (shadow.span().0 as usize % PIECE) as u32, covered)).collect();
    for (list, mode) in [(pre, 0u32), (post, 1u32)] {
        // SAFETY: the list is not on the card (its plan has landed, or it is
        // new); live buffers; the pass's own root signature.
        if let Err(e) = unsafe { record(list, root, pso, &passes, hashes_gpu, bits_gpu, mode) } {
            tracing::warn!(error = %e, "GPU change detection: a pass could not be recorded; the CPU compares");
            return refused();
        }
    }
    let bytes: u64 = copies.iter().flat_map(|(_, _, c)| c.spans.iter()).map(|s| u64::from(s.pieces) * PIECE as u64).sum();
    STATS[0].fetch_add(1, Relaxed);
    STATS[1].fetch_add(copies.len() as u64, Relaxed);
    STATS[2].fetch_add(bytes, Relaxed);
    STATS[3].fetch_add(u64::from(pieces), Relaxed);
    plan.copies = copies.into_iter().map(|(_, _, c)| c).collect();
    Some(plan)
}

/// Records one pass over `passes` (each the copy's buffer, its readable
/// bytes, its skew, its spans) into `list`, closed at the end.
///
/// # Safety
/// The list's allocator is not in use on the card, and the buffers are live.
unsafe fn record(
    (allocator, list): &Prelude,
    root: &ID3D12RootSignature,
    pso: &ID3D12PipelineState,
    passes: &[(u64, u32, u32, &Covered)],
    hashes: u64,
    bits: u64,
    mode: u32,
) -> windows::core::Result<()> {
    const MOST: u32 = D3D12_CS_DISPATCH_MAX_THREAD_GROUPS_PER_DIMENSION;
    // SAFETY: the caller's.
    unsafe {
        allocator.Reset()?;
        list.Reset(allocator, None)?;
        let timed = crate::cardmeter::begin(list, crate::cardmeter::Kind::Check);
        // What came before on the queue, first: the earlier flights' shaders
        // in front of the first pass, this submission's behind the second.
        crate::barstat::rb(list, &[D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
            },
        }]);
        list.SetComputeRootSignature(root);
        list.SetPipelineState(pso);
        list.SetComputeRootUnorderedAccessView(2, hashes);
        list.SetComputeRootUnorderedAccessView(3, bits);
        for &(buffer, size, skew, covered) in passes {
            list.SetComputeRootShaderResourceView(1, buffer);
            for span in &covered.spans {
                let mut done = 0;
                while done < span.pieces {
                    let n = (span.pieces - done).min(MOST);
                    let constants = [span.first + done, skew, size, n, span.at + done, mode];
                    list.SetComputeRoot32BitConstants(0, 6, constants.as_ptr().cast(), 0);
                    list.Dispatch(n, 1, 1);
                    done += n;
                }
            }
        }
        // And what the pass read and wrote, before what follows on the queue
        // (the first pass also goes in a queue call of its own, [`send_pre`]).
        crate::barstat::rb(list, &[D3D12_RESOURCE_BARRIER {
            Type: D3D12_RESOURCE_BARRIER_TYPE_UAV,
            Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE,
            Anonymous: D3D12_RESOURCE_BARRIER_0 {
                UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }),
            },
        }]);
        crate::cardmeter::end(list, timed);
        list.Close()
    }
}

/// Sends a plan's first pass on `queue`, in a queue call of its own, right
/// before the submission's lists, not among them. The pass reads the copies
/// as shader resources, promoted from the common state; the title's lists
/// write them as unordered access, promoted from the common state too, and
/// no barrier of ours can name those copies (the title's lists never move
/// them by barriers either). Within one queue call a buffer promoted to a
/// read state stays in it until the call ends, and only then decays to the
/// common state (D3D12, "Implicit State Transitions": decay happens when the
/// call has finished on the card); from there the next call's promotion to
/// unordered access is the ordinary one. A UAV barrier at the pass's end
/// (there is one) does not by itself order a shader read against another
/// list's write. The debug layer with GPU-based validation says nothing of
/// either order, on the software adapter and on an RTX 5090 (2026-11-29,
/// `debug_layer_on_the_first_pass` below): it neither shows the hazard of
/// one call nor rules it out, so the order the rules above give is used.
pub(super) fn send_pre(queue: &ID3D12CommandQueue, plan: &Plan) {
    super::before_send(queue);
    // SAFETY: a closed list of ours, its buffers alive with the plan.
    unsafe { queue.ExecuteCommandLists(&[Some(plan.pre.clone())]) };
}

/// Sends a plan's second pass on `queue`, in a queue call of its own, right
/// after the submission's lists and before the signal of its flight (whose
/// fence then covers both). For the same reason as [`send_pre`], the other
/// way round: the title's lists leave the copies promoted to unordered
/// access until their call ends, and the pass reads them as shader
/// resources, promoted from the common state they decay to then.
pub(super) fn send_post(queue: &ID3D12CommandQueue, plan: &Plan) {
    // SAFETY: a closed list of ours, its buffers alive with the plan.
    unsafe { queue.ExecuteCommandLists(&[Some(plan.post.clone())]) };
}

/// Of a copy's 64 KiB block of title memory in a [`Cover`]: changed.
const DIRTY: u8 = 1;
/// Of a copy's block in a [`Cover`]: a flight declared it without passes.
const SCAN: u8 = 2;

/// What the flights landing together found, per copy and 64 KiB block of
/// title memory: changed, to be compared on the CPU, or (0) the same.
#[derive(Default, Debug)]
pub(crate) struct Cover {
    by_copy: HashMap<u64, HashMap<usize, u8>>,
    /// [`OWED`] when the cover was made: compared whatever the bits say.
    owed: Blocks,
}

impl Cover {
    /// Notes the declared ranges of one copy of one flight; `found`: what
    /// that flight's passes found of the copy (its place for a block, and
    /// the bits), if it had passes for it.
    fn note(&mut self, id: u64, ranges: &[(usize, usize)], found: Option<(&Covered, &[u32])>) {
        let blocks = self.by_copy.entry(id).or_default();
        for (from, to) in joined(ranges) {
            for block in from / PIECE..=(to - 1) / PIECE {
                let state = match found.and_then(|(c, bits)| c.place(block).map(|at| bit(bits, at))) {
                    Some(true) => DIRTY,
                    Some(false) => 0,
                    None => SCAN,
                };
                *blocks.entry(block).or_insert(0) |= state;
            }
        }
    }

    /// Whether block `block` of copy `id` is to be compared on the CPU:
    /// changed, declared by a flight without passes, or not known here.
    pub(crate) fn keep(&self, id: u64, block: usize) -> bool {
        self.by_copy.get(&id).and_then(|b| b.get(&block)).is_none_or(|&s| s != 0)
            || self.owed.get(&id).is_some_and(|o| o.contains(&block))
    }
}

/// The [`Cover`] of flights landing together, each with its declared ranges
/// and its plan; `None` if none of them had passes (the CPU compares all, as
/// before).
pub(super) fn cover<'a>(flights: impl IntoIterator<Item = (&'a [Declared], Option<&'a Plan>)>) -> Option<Cover> {
    // With the switch off no flight has a plan: nothing is built (a few
    // pointers looked at per landing).
    let flights: Vec<(&[Declared], Option<&Plan>)> = flights.into_iter().collect();
    if flights.iter().all(|(_, plan)| plan.is_none()) {
        return None;
    }
    let began = std::time::Instant::now();
    let mut cover = Cover::default();
    let mut ids = std::collections::BTreeSet::new();
    for (back, plan) in flights {
        // Without its bits a plan vouches for nothing: its pieces are the CPU's.
        let bits = plan.and_then(Plan::read_bits);
        if let Some(bits) = &bits {
            STATS[4].fetch_add(bits.iter().map(|w| u64::from(w.count_ones())).sum(), Relaxed);
        }
        for (shadow, ranges) in back {
            if shadow.carded() {
                continue;
            }
            let found = plan.and_then(|p| p.copy(shadow.id())).zip(bits.as_deref());
            cover.note(shadow.id(), ranges, found);
            ids.insert(shadow.id());
        }
    }
    cover.owed = owed_of(&ids);
    STATS[9].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
    Some(cover)
}

/// Blocks by copy: 64 KiB blocks of title memory.
type Blocks = HashMap<u64, std::collections::BTreeSet<usize>>;

/// Per copy, the 64 KiB blocks of title memory that a compare at a landing
/// found differing from the reference (the snapshot) and that no compare
/// since has found the same again, whole. The CPU's way finds such a block
/// again at every landing that looks at it, until its merge took: one whose
/// title memory could not be read is left as it is for the next flight that
/// declared the range (`Shadow::relay_merge`, `land::piece`). With passes on
/// the card that next flight may not have written it, and then does not flag
/// it: such blocks are compared on the CPU, flagged or not, until found the
/// same.
///
/// A block is noted when found differing, also when its merge then takes
/// (the merge does not say which of its paths failed); a merged block is
/// found the same at the next compare that holds it whole and is let go
/// then. Entries of a copy go when its snapshot is given back
/// (`Shadow::copy_back_done`: the next snapshot is taken from the copy as it
/// is, so the CPU's way would not find the difference either) and when the
/// copy is dropped ([`forget`]). shortcut: a block compared only in parts, at
/// every landing, stays owed until one compare holds it whole or the
/// snapshot goes: some extra compares of 64 KiB, never one too few.
static OWED: Mutex<Option<Blocks>> = Mutex::new(None);

/// Whether [`OWED`] may hold anything: [`forget`] looks at the lock only then
/// (with the switch off it never does).
static ANY_OWED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// [`OWED`]'s entries of the copies `ids` (those of the landing at hand).
fn owed_of(ids: &std::collections::BTreeSet<u64>) -> Blocks {
    let owed = OWED.lock().unwrap_or_else(|e| e.into_inner());
    let Some(owed) = owed.as_ref() else {
        return Blocks::new();
    };
    ids.iter().filter_map(|id| Some((*id, owed.get(id)?.clone()))).collect()
}

/// Copy `id`'s snapshot was given back, or the copy is gone: nothing of it
/// is owed any more.
pub(crate) fn forget(id: u64) {
    if !ANY_OWED.load(Relaxed) {
        return;
    }
    let mut owed = OWED.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(owed) = owed.as_mut() {
        owed.remove(&id);
        ANY_OWED.store(!owed.is_empty(), Relaxed);
    }
}

/// What one landing's compares of a copy found, over all its ranges: blocks
/// compared whole and blocks found differing.
#[derive(Default, Debug)]
struct Tally {
    whole: std::collections::BTreeSet<usize>,
    differing: std::collections::BTreeSet<usize>,
}

/// Notes in `tally` one range `[lo, hi)` of a copy of title memory
/// `[start, end)` that was compared where `keep` says, and the blocks found
/// differing in it. A block counts as compared whole only if this one range
/// holds all of it that lies in the copy.
fn tally_range(tally: &mut Tally, (start, end): (usize, usize), (lo, hi): (usize, usize), keep: impl Fn(usize) -> bool, differing: impl IntoIterator<Item = usize>) {
    if lo >= hi {
        return;
    }
    for block in lo / PIECE..=(hi - 1) / PIECE {
        let (a, b) = ((block * PIECE).max(start), ((block + 1) * PIECE).min(end));
        if lo <= a && b <= hi && keep(block) {
            tally.whole.insert(block);
        }
    }
    tally.differing.extend(differing);
}

/// After a landing's compares: per copy, blocks found differing by any of its
/// ranges are owed; blocks compared whole and found differing by none are
/// not any more.
fn settle(owed: &mut Blocks, tallies: HashMap<u64, Tally>) {
    for (id, tally) in tallies {
        let blocks = owed.entry(id).or_default();
        for b in tally.whole.difference(&tally.differing) {
            blocks.remove(b);
        }
        blocks.extend(tally.differing);
        if blocks.is_empty() {
            owed.remove(&id);
        }
    }
}

/// [`crate::shadow::find_all`] of `work`, the CPU comparing only what `cover`
/// keeps.
pub(super) fn find(work: &[(Arc<Shadow>, usize, usize)], cover: &Cover) -> Vec<Vec<(usize, usize)>> {
    let began = std::time::Instant::now();
    let (found, [all, compared]) = crate::shadow::find_where(work, &|id, block| cover.keep(id, block));
    // What was compared, and what of it differs, for [`OWED`]. (A copy without
    // a snapshot was not compared: it neither owes nor pays.)
    {
        let mut tallies: HashMap<u64, Tally> = HashMap::new();
        for ((shadow, address, end), found) in work.iter().zip(&found) {
            let (start, len) = shadow.span();
            let (start, end_of) = (start as usize, (start + len) as usize);
            if !shadow.has_snapshot() {
                continue;
            }
            let id = shadow.id();
            let differing = found.iter().map(|&(at, _)| (start + at) / PIECE);
            tally_range(tallies.entry(id).or_default(), (start, end_of), ((*address).max(start), (*end).min(end_of)), |b| cover.keep(id, b), differing);
        }
        let mut owed = OWED.lock().unwrap_or_else(|e| e.into_inner());
        let owed = owed.get_or_insert_with(HashMap::new);
        settle(owed, tallies);
        ANY_OWED.store(!owed.is_empty(), Relaxed);
    }
    STATS[5].fetch_add(all, Relaxed);
    STATS[6].fetch_add(compared, Relaxed);
    STATS[7].fetch_add(began.elapsed().as_nanos() as u64, Relaxed);
    found
}

/// A submission whose passes were not made because it is published.
pub(super) fn published() {
    STATS[11].fetch_add(1, Relaxed);
}

/// The frame-rate line's part, once a second, with the switch on.
pub(super) fn line(frames: f64) {
    if !on() {
        return;
    }
    let s: [u64; 12] = std::array::from_fn(|i| STATS[i].swap(0, Relaxed));
    let per = |v: u64| v as f64 / frames;
    let mb = |v: u64| v as f64 / 1e6 / frames;
    let ms = |ns: u64| ns as f64 / 1e6 / frames;
    let left = s[5].saturating_sub(s[6]);
    // The CPU's time for what it left out, at the rate it compared the rest.
    let saved = if s[6] > 0 { format!("{:.2}", left as f64 * (s[7] as f64 / s[6] as f64) / 1e6 / frames) } else { "n/a".into() };
    tracing::info!(
        "GPU change detection per frame (VICTORY_GPU_DIRTY=1): {:.1} plans, {:.1} copies, {:.1} MB in {:.0} pieces compared on the \
         card, {:.0} found changed; at landings the CPU compared {:.1} MB of {:.1} ({:.1} MB left out, about {saved} ms saved at the \
         rate it compared the rest); added on the CPU {:.2} ms making the passes, {:.2} ms reading the bits, {:.2} ms comparing what \
         they kept, no wait of its own (the bits come with the flight; the card's time is in the card meter's compare lists); left \
         to the CPU: {:.1} copies under 1 MiB, {:.1} submissions published or without memory",
        per(s[0]),
        per(s[1]),
        mb(s[2]),
        per(s[3]),
        per(s[4]),
        mb(s[6]),
        mb(s[5]),
        mb(left),
        ms(s[8]),
        ms(s[9]),
        ms(s[7]),
        per(s[10]),
        per(s[11]),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: usize = 0x2000_0000 + 0x1230;

    #[test]
    fn pieces_are_cut_where_title_blocks_end() {
        // The copy starts inside a block: its piece 0 is that block.
        assert_eq!(pieces_of(START, START, START + 1), Some((0, 1)));
        let block = (START / PIECE + 1) * PIECE;
        assert_eq!(pieces_of(START, block - 1, block + 1), Some((0, 2)));
        assert_eq!(pieces_of(START, block, block + PIECE), Some((1, 1)));
        assert_eq!(pieces_of(START, block, block + PIECE + 1), Some((1, 2)));
        assert_eq!(pieces_of(START, START + 5, START + 5), None);
        assert_eq!(pieces_of(START, START - 1, START + 5), None);
    }

    #[test]
    fn a_place_is_found_in_its_span_and_nowhere_else() {
        let c = Covered {
            id: 7,
            base: 100,
            spans: vec![Span { first: 0, pieces: 3, at: 0 }, Span { first: 10, pieces: 2, at: 3 }, Span { first: 40, pieces: 1, at: 5 }],
        };
        assert_eq!(c.place(100), Some(0));
        assert_eq!(c.place(102), Some(2));
        assert_eq!(c.place(103), None);
        assert_eq!(c.place(109), None);
        assert_eq!(c.place(110), Some(3));
        assert_eq!(c.place(111), Some(4));
        assert_eq!(c.place(112), None);
        assert_eq!(c.place(140), Some(5));
        assert_eq!(c.place(99), None);
    }

    #[test]
    fn bits_are_read_word_by_word() {
        let bits = [0b1010u32, 1 << 31];
        assert!(!bit(&bits, 0));
        assert!(bit(&bits, 1));
        assert!(bit(&bits, 3));
        assert!(bit(&bits, 63));
        assert!(!bit(&bits, 62));
        assert!(bit(&bits, 64), "past the end: counts as set, compared on the CPU");
    }

    /// A copy's entries go when it is forgotten (its snapshot given back, or
    /// the copy dropped), and only its own.
    #[test]
    fn forgetting_a_copy_clears_what_it_owed() {
        let (a, b) = (u64::MAX - 1, u64::MAX - 2);
        {
            let mut owed = OWED.lock().unwrap_or_else(|e| e.into_inner());
            let owed = owed.get_or_insert_with(HashMap::new);
            owed.insert(a, [1, 2].into());
            owed.insert(b, [3].into());
            ANY_OWED.store(true, Relaxed);
        }
        forget(a);
        let ids = [a, b].into();
        let left = owed_of(&ids);
        assert!(!left.contains_key(&a));
        assert_eq!(left.get(&b), Some(&[3].into()));
        forget(b);
        assert!(owed_of(&ids).is_empty());
    }

    /// With no flight carrying a plan (the switch off) no cover is made.
    #[test]
    fn no_plan_no_cover() {
        let back: Vec<Declared> = Vec::new();
        assert!(cover([(back.as_slice(), None), (back.as_slice(), None)]).is_none());
        assert!(cover(std::iter::empty()).is_none());
    }

    /// A block a compare found differing stays the CPU's at later landings,
    /// whatever the bits say, until a compare finds it the same; a plan
    /// without bits vouches for nothing.
    #[test]
    fn owed_blocks_are_compared_until_found_the_same() {
        let base = START / PIECE;
        let c = Covered { id: 9, base, spans: vec![Span { first: 0, pieces: 2, at: 0 }] };
        let range = [(START, (base + 2) * PIECE)];
        let mut owed = Blocks::new();
        let copy = (START, (base + 2) * PIECE);
        let landing = |keep: &dyn Fn(usize) -> bool, ranges: &[((usize, usize), Vec<usize>)]| {
            let mut tally = Tally::default();
            for (range, differing) in ranges {
                tally_range(&mut tally, copy, *range, keep, differing.clone());
            }
            HashMap::from([(9u64, tally)])
        };
        // Landing 1 compared both blocks; block 1 differs (its merge may not take).
        settle(&mut owed, landing(&|_| true, &[(copy, vec![base + 1])]));
        // Landing 2: the bits say nothing changed.
        let mut cover = Cover { owed: owed.clone(), ..Default::default() };
        cover.note(9, &range, Some((&c, &[0])));
        assert!(!cover.keep(9, base));
        assert!(cover.keep(9, base + 1), "owed: compared though not flagged");
        // Two ranges of one landing in block 1: the first finds it differing,
        // the second, in the same block, the same. Still owed.
        let block1 = (base + 1) * PIECE;
        settle(&mut owed, landing(&|_| true, &[((block1, block1 + 100), vec![base + 1]), ((block1 + 200, block1 + 300), vec![])]));
        assert!(owed[&9].contains(&(base + 1)));
        // Compared only in part and found the same: still owed.
        settle(&mut owed, landing(&|_| true, &[((block1 + 8, block1 + PIECE), vec![])]));
        assert!(owed[&9].contains(&(base + 1)));
        // Not kept (not compared): still owed.
        settle(&mut owed, landing(&|_| false, &[(copy, vec![])]));
        assert!(owed[&9].contains(&(base + 1)));
        // Compared whole and found the same: paid.
        settle(&mut owed, landing(&|_| true, &[((block1, block1 + PIECE), vec![])]));
        assert!(owed.is_empty());
        let mut cover = Cover { owed, ..Default::default() };
        cover.note(9, &range, Some((&c, &[0])));
        assert!(!cover.keep(9, base + 1));
        // No bits: everything the CPU's.
        let mut cover = Cover::default();
        cover.note(9, &range, None);
        assert!(cover.keep(9, base) && cover.keep(9, base + 1));
    }

    /// The D3D12 debug layer with GPU-based validation on the software
    /// adapter, over the order the passes run in: the first pass reads a
    /// copy as a root shader resource, then a list writes the same copy as a
    /// root unordered-access view. Once in one queue call (as the first
    /// commit had it) and once in two (as [`send_pre`] sends it); what the
    /// layer says of each is printed, and the second must be clean. Run on
    /// WARP and (`VICTORY_TEST_HARDWARE=1`) an RTX 5090 on 2026-11-29: no
    /// message for either, after a check that the layer reports at all.
    #[test]
    #[ignore = "enables the D3D12 debug layer for the whole process: VICTORY_TEST_DEBUG_LAYER=1, alone"]
    fn debug_layer_on_the_first_pass() {
        if std::env::var_os("VICTORY_TEST_DEBUG_LAYER").is_none_or(|v| v != "1") {
            return;
        }
        // SAFETY: enabling the layer before any device of this process is made.
        unsafe {
            let mut debug: Option<ID3D12Debug> = None;
            if D3D12GetDebugInterface(&mut debug).is_err() {
                return;
            }
            let Some(debug) = debug else { return };
            debug.EnableDebugLayer();
            if let Ok(d1) = debug.cast::<ID3D12Debug1>() {
                d1.SetEnableGPUBasedValidation(true);
            }
        }
        // (`VICTORY_TEST_HARDWARE=1`: on the first hardware adapter instead.)
        let hardware = std::env::var_os("VICTORY_TEST_HARDWARE").is_some_and(|v| v == "1");
        let Some(warp) = crate::indirect::tests::WarpHarness::on(!hardware) else { return };
        let device = warp.device.clone();
        let code = crate::hlsl::compile_for("gpu change detection", GPU_DIRTY, "main", "cs_5_1").expect("the passes must compile");
        // SAFETY: plain object creation; the blob's own bytes.
        let (root, pso, queue, fence) = unsafe {
            let bytes = code.as_slice();
            let root: ID3D12RootSignature = device.CreateRootSignature(0, bytes).unwrap();
            let pso: ID3D12PipelineState = device
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
                    ..Default::default()
                })
                .unwrap();
            let queue: ID3D12CommandQueue =
                device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() }).unwrap();
            let fence: ID3D12Fence = device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap();
            (root, pso, queue, fence)
        };
        let (_copy, _, copy_gpu) = warp.shared_buffer(PIECE as u64);
        let (_other, _, other_gpu) = warp.shared_buffer(PIECE as u64);
        let (_hashes, _, hashes_gpu) = warp.shared_buffer(64);
        let (_bits, _, bits_gpu) = warp.shared_buffer(64);
        let (spare, _, _) = warp.shared_buffer(64);
        // A list of one pass: `read` as the shader resource, `write` as the
        // hashes it stores.
        let list_of = |read: u64, write: u64| -> (ID3D12CommandAllocator, ID3D12GraphicsCommandList) {
            // SAFETY: plain recording into a new list; live buffers.
            unsafe {
                let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
                let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
                list.SetComputeRootSignature(&root);
                list.SetPipelineState(&pso);
                list.SetComputeRootShaderResourceView(1, read);
                list.SetComputeRootUnorderedAccessView(2, write);
                list.SetComputeRootUnorderedAccessView(3, bits_gpu);
                let constants = [0u32, 0, PIECE as u32, 1, 0, 0];
                list.SetComputeRoot32BitConstants(0, 6, constants.as_ptr().cast(), 0);
                list.Dispatch(1, 1, 1);
                list.Close().unwrap();
                (allocator, list)
            }
        };
        let info = device.cast::<ID3D12InfoQueue>().ok();
        let mut value = 0;
        let mut run = |calls: &[&[&ID3D12GraphicsCommandList]]| -> Vec<String> {
            // SAFETY: closed lists, our queue and fence; the info queue's
            // messages copied out in their own size.
            unsafe {
                for call in calls {
                    let lists: Vec<Option<ID3D12CommandList>> = call.iter().map(|l| l.cast().ok()).collect();
                    queue.ExecuteCommandLists(&lists);
                }
                value += 1;
                queue.Signal(&fence, value).unwrap();
                while fence.GetCompletedValue() < value {
                    std::thread::yield_now();
                }
                let mut said = Vec::new();
                if let Some(q) = &info {
                    for i in 0..q.GetNumStoredMessages() {
                        let mut size = 0;
                        if q.GetMessage(i, None, &mut size).is_err() || size == 0 {
                            continue;
                        }
                        let mut buf = vec![0u64; size.div_ceil(8)];
                        let m = buf.as_mut_ptr().cast::<D3D12_MESSAGE>();
                        if q.GetMessage(i, Some(m), &mut size).is_ok() && (*m).Severity.0 <= D3D12_MESSAGE_SEVERITY_WARNING.0 {
                            let text = std::slice::from_raw_parts((*m).pDescription, (*m).DescriptionByteLength);
                            said.push(format!("sev {}: {}", (*m).Severity.0, String::from_utf8_lossy(text).trim_end_matches('\0')));
                        }
                    }
                    q.ClearStoredMessages();
                }
                said
            }
        };
        // (What recording said before, for each case: kept with it.)
        if let Some(q) = &info {
            // SAFETY: a plain call.
            unsafe { q.ClearStoredMessages() };
        }
        assert!(info.is_some(), "the debug layer's info queue");
        // That the layer looks at all: a transition to the same state is an
        // error it reports while recording (the list is never sent: the
        // device would be removed).
        // SAFETY: plain recording into a new list; a live buffer.
        let _wrong = unsafe {
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap();
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap();
            list.ResourceBarrier(&[crate::host::transition(&spare, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_DEST)]);
            let _ = list.Close();
            (allocator, list)
        };
        let sanity = run(&[]);
        eprintln!("a wrong barrier: {} messages {sanity:#?}", sanity.len());
        assert!(!sanity.is_empty(), "the debug layer says nothing of a wrong barrier: it is not on");
        let (_a1, pre) = list_of(copy_gpu, hashes_gpu);
        let (_b1, title) = list_of(other_gpu, copy_gpu);
        let one_call = run(&[&[&pre, &title]]);
        eprintln!("one queue call: {} messages {one_call:#?}", one_call.len());
        let (_a2, pre) = list_of(copy_gpu, hashes_gpu);
        let (_b2, title) = list_of(other_gpu, copy_gpu);
        let two_calls = run(&[&[&pre], &[&title]]);
        eprintln!("two queue calls: {} messages {two_calls:#?}", two_calls.len());
        assert!(two_calls.is_empty(), "the first pass in a call of its own: {two_calls:?}");
    }

    #[test]
    fn joined_ranges_merge_where_they_touch() {
        assert_eq!(joined(&[(10, 20), (0, 5), (5, 8), (15, 30), (40, 40)]), vec![(0, 8), (10, 30)]);
    }

    /// Blocks of a copy are left out only where every flight that declared
    /// them had passes over them and they came out the same.
    #[test]
    fn the_cover_keeps_what_any_flight_could_not_vouch_for() {
        let base = START / PIECE;
        let c = Covered { id: 1, base, spans: vec![Span { first: 0, pieces: 4, at: 0 }] };
        // Piece 2 changed.
        let bits = [0b0100u32];
        let range = [(START, (base + 4) * PIECE)];
        let mut cover = Cover::default();
        cover.note(1, &range, Some((&c, &bits)));
        assert!(!cover.keep(1, base));
        assert!(!cover.keep(1, base + 1));
        assert!(cover.keep(1, base + 2));
        assert!(!cover.keep(1, base + 3));
        // Not declared by these flights, or another copy: compared.
        assert!(cover.keep(1, base + 4));
        assert!(cover.keep(2, base));
        // A second flight declared piece 1 without passes: piece 1 is the
        // CPU's again, the others stay as found.
        cover.note(1, &[((base + 1) * PIECE + 8, (base + 1) * PIECE + 16)], None);
        assert!(!cover.keep(1, base));
        assert!(cover.keep(1, base + 1));
        assert!(!cover.keep(1, base + 3));
        // A flight with passes that does not cover a block it declared
        // (outside its spans) leaves it to the CPU.
        let mut cover = Cover::default();
        cover.note(1, &[(START, (base + 6) * PIECE)], Some((&c, &bits)));
        assert!(cover.keep(1, base + 5));
        assert!(!cover.keep(1, base + 3));
    }

    #[test]
    fn the_pool_gives_the_smallest_that_fits() {
        let mut kept = vec![(1u8, 256u64), (2, 64), (3, 128)];
        assert_eq!(take_fitting(&mut kept, 100, |k| k.1), Some((3, 128)));
        assert_eq!(take_fitting(&mut kept, 300, |k| k.1), None);
        assert_eq!(take_fitting(&mut kept, 1, |k| k.1), Some((2, 64)));
        assert_eq!(rounded(1), 64 << 10);
        assert_eq!(rounded((64 << 10) + 1), 128 << 10);
    }

    /// The two passes on the software adapter: a byte changed between them
    /// sets the bit of its piece and no other; a piece changed back to its
    /// bytes, or not changed, has none; a skewed copy is cut where title
    /// blocks end; the readable size clamps the last piece. Skipped where
    /// there is no software adapter.
    #[test]
    fn warp_gpu_dirty_flags_exactly_the_changed_pieces() {
        let Some(warp) = crate::indirect::tests::WarpHarness::new() else { return };
        check_passes(warp);
    }

    #[test]
    #[ignore = "requires a hardware D3D12 adapter"]
    fn hardware_gpu_dirty_flags_exactly_the_changed_pieces() {
        let gpu = crate::indirect::tests::WarpHarness::on(false).expect("a hardware D3D12 adapter");
        check_passes(gpu);
    }

    fn check_passes(mut warp: crate::indirect::tests::WarpHarness) {
        let code = crate::hlsl::compile_for("gpu change detection", GPU_DIRTY, "main", "cs_5_1").expect("the passes must compile");
        // SAFETY: the blob's own bytes; its root signature is inside it.
        let (root, pso) = unsafe {
            let bytes = code.as_slice();
            let root: ID3D12RootSignature = warp.device.CreateRootSignature(0, bytes).unwrap();
            let pso: ID3D12PipelineState = warp
                .device
                .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                    pRootSignature: std::mem::transmute_copy(&root),
                    CS: D3D12_SHADER_BYTECODE { pShaderBytecode: bytes.as_ptr().cast(), BytecodeLength: bytes.len() },
                    ..Default::default()
                })
                .unwrap();
            (root, pso)
        };
        // A copy that starts 0x1230 into a block: its pieces 0..5, the last
        // one cut by the buffer's end.
        let skew = 0x1230u32;
        let size = 4 * PIECE as u32 + 0x800 - skew;
        let (_now, now_ptr, now_gpu) = warp.shared_buffer(u64::from(size));
        let (_hashes, _, hashes_gpu) = warp.shared_buffer(16 * 8);
        let (_bits, bits_ptr, bits_gpu) = warp.shared_buffer(4);
        let content: Vec<u8> = (0..size as usize).map(|i| (i * 31 + i / 251) as u8).collect();
        // SAFETY: the mapping holds `size` bytes.
        unsafe { std::ptr::copy_nonoverlapping(content.as_ptr(), now_ptr, size as usize) };
        // Two spans: pieces 0..2 at places 0..2, pieces 3..5 at places 2..4.
        let spans = [Span { first: 0, pieces: 2, at: 0 }, Span { first: 3, pieces: 2, at: 2 }];
        let run = |warp: &mut crate::indirect::tests::WarpHarness, mode: u32| -> u32 {
            // SAFETY: our open list, live buffers, the pass's own root
            // signature; the mappings hold what is read and written.
            unsafe {
                if mode == 1 {
                    bits_ptr.cast::<u32>().write_volatile(0);
                }
                warp.list.SetComputeRootSignature(&root);
                warp.list.SetPipelineState(&pso);
                warp.list.SetComputeRootShaderResourceView(1, now_gpu);
                warp.list.SetComputeRootUnorderedAccessView(2, hashes_gpu);
                warp.list.SetComputeRootUnorderedAccessView(3, bits_gpu);
                for s in &spans {
                    let constants = [s.first, skew, size & !15, s.pieces, s.at, mode];
                    warp.list.SetComputeRoot32BitConstants(0, 6, constants.as_ptr().cast(), 0);
                    warp.list.Dispatch(s.pieces, 1, 1);
                }
            }
            warp.submit_and_wait();
            // SAFETY: as above.
            unsafe { bits_ptr.cast::<u32>().read_volatile() }
        };
        // SAFETY (each): inside the mapping.
        let set = |at: usize, value: u8| unsafe { now_ptr.add(at).write_volatile(value) };
        // Offsets in the copy of a byte in each piece: piece k begins at
        // k * 64 KiB - skew (piece 0 at 0).
        let in_piece = |k: usize| (k * PIECE).saturating_sub(skew as usize) + 77;
        run(&mut warp, 0);
        assert_eq!(run(&mut warp, 1), 0, "nothing changed");
        // Piece 1 (place 1) and piece 4 (place 3) changed.
        set(in_piece(1), content[in_piece(1)] ^ 0x40);
        set(in_piece(4), content[in_piece(4)] ^ 0x01);
        assert_eq!(run(&mut warp, 1), 0b1010);
        // Piece 2 is in no span: its change is not looked at.
        set(in_piece(2), content[in_piece(2)] ^ 0x80);
        assert_eq!(run(&mut warp, 1), 0b1010);
        // Changed back: as first hashed.
        set(in_piece(1), content[in_piece(1)]);
        set(in_piece(4), content[in_piece(4)]);
        assert_eq!(run(&mut warp, 1), 0);
        // The last byte the size lets be read, and the first of piece 3.
        let last = (size & !15) as usize - 1;
        set(last, content[last] ^ 0x10);
        set(in_piece(3) - 77, content[in_piece(3) - 77] ^ 0x10);
        assert_eq!(run(&mut warp, 1), 0b1100);
        // Hashed anew: the same again.
        run(&mut warp, 0);
        assert_eq!(run(&mut warp, 1), 0);
    }
}
