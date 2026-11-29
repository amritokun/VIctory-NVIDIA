//! Ranges of a copy in the card's memory that shaders may write, so big that
//! nearly all of them is never written (`VICTORY_WIDE_PIECES=1`; off unless
//! asked for, or flipped while the title runs by `VICTORY_AB`).
//!
//! The title's skinning passes write through a view of its whole 174 MB heap
//! (`host::card_steps` tells of them), so fifteen submissions a frame each
//! declared all of it written: the card compared all of it after each (2,752
//! pieces of 64 KiB, 6.9 ms of a 34 ms frame on an RTX 5060 Ti, capture
//! 1128-1), and everything the title's CPU put into the heap meanwhile, its
//! ring of constants above all, lay under flights' writes: some 6,000 constant
//! buffers a frame done on the card (`card_steps`), the title's bytes merged
//! in beside the flights' (`Shadow::merge_under_writes`), 5 to 7 ms of the
//! submitting thread. What the passes change is a few hundred pieces a frame.
//!
//! As `crate::picked` has it for views picked from the heap: the compare on
//! the card says what changed since it last looked, whoever wrote it, and a
//! piece written once is written again. So of a declared range of a copy in
//! the card's memory of [`least`] bytes or more:
//!
//! - for the copy's first [`warm`] frames the range is declared whole, as
//!   before, and the pieces the compares find changed are noted;
//! - from then on only the noted pieces of it are declared;
//! - once a frame [`look_bytes`] of the widest such range, in turn, are
//!   compared and not declared, in a submission that declares nothing of the
//!   copy: a piece found changed there is noted, and declared from then on.
//!
//! What lands in a piece not noted yet stays on the card until it is found
//! (the range is looked through every few frames) and goes to title memory
//! with the next declared write of it, as with `crate::picked`. Until then a
//! refresh of that piece's 64 KiB, if the title wrote some of its bytes, sends
//! the title's over it: the pieces both the CPU and the shaders write are the
//! ones found in the first frames, which declare everything.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, OnceLock, Weak};

use crate::shadow::Shadow;

/// The pieces the compare on the card cuts copies into: 64 KiB of title memory.
const PIECE: usize = 64 << 10;

/// Whether big declared ranges are narrowed to the pieces found written.
pub(crate) fn on() -> bool {
    crate::asked_for!("VICTORY_WIDE_PIECES")
}

fn number(name: &str) -> Option<usize> {
    std::env::var(name).ok()?.trim().parse().ok()
}

/// The least declared range that is narrowed, in bytes (`VICTORY_WIDE_PIECES_MB`, 32).
pub(crate) fn least() -> usize {
    static LEAST: OnceLock<usize> = OnceLock::new();
    *LEAST.get_or_init(|| number("VICTORY_WIDE_PIECES_MB").unwrap_or(32).max(1) << 20)
}

/// Frames a copy's big ranges are declared whole first (`VICTORY_WIDE_WARM`, 64).
fn warm() -> u64 {
    static WARM: OnceLock<u64> = OnceLock::new();
    *WARM.get_or_init(|| number("VICTORY_WIDE_WARM").unwrap_or(64) as u64)
}

/// Bytes of each such copy looked at in turn per frame (`VICTORY_WIDE_LOOK_MB`, 32).
fn look_bytes() -> usize {
    static LOOK: OnceLock<usize> = OnceLock::new();
    *LOOK.get_or_init(|| number("VICTORY_WIDE_LOOK_MB").unwrap_or(32).max(1) << 20)
}

/// What is known of one copy.
struct Wide {
    copy: Weak<Shadow>,
    /// The widest big range declared of it, title addresses.
    from: usize,
    to: usize,
    /// The pieces (title address / [`PIECE`]) found written: a bit each, from
    /// piece `base` on.
    base: usize,
    noted: Vec<u64>,
    count: usize,
    /// The frame its first big range was declared in.
    first: u64,
    /// The frame of its last look, and where the next begins.
    looked: u64,
    next: usize,
}

impl Wide {
    fn new(copy: Weak<Shadow>, start: usize, from: usize, to: usize, frame: u64) -> Self {
        Wide { copy, from, to, base: start / PIECE, noted: Vec::new(), count: 0, first: frame, looked: u64::MAX, next: from }
    }

    /// Whether the copy's big ranges are still declared whole.
    fn warming(&self, frame: u64) -> bool {
        frame.saturating_sub(self.first) < warm()
    }

    /// Notes piece `piece`; whether it was new.
    fn note(&mut self, piece: usize) -> bool {
        let Some(i) = piece.checked_sub(self.base) else {
            return false;
        };
        if self.noted.len() <= i / 64 {
            self.noted.resize(i / 64 + 1, 0);
        }
        let bit = 1u64 << (i % 64);
        let word = &mut self.noted[i / 64];
        if *word & bit != 0 {
            return false;
        }
        *word |= bit;
        self.count += 1;
        true
    }

    /// The noted pieces of title memory `[from, to)`, as runs cut to it.
    fn runs(&self, from: usize, to: usize) -> Vec<(usize, usize)> {
        let mut out: Vec<(usize, usize)> = Vec::new();
        if from >= to {
            return out;
        }
        let (first, last) = (from / PIECE, (to - 1) / PIECE);
        let lo_word = first.saturating_sub(self.base) / 64;
        for (w, &bits) in self.noted.iter().enumerate().skip(lo_word) {
            if bits == 0 {
                continue;
            }
            let mut rest = bits;
            while rest != 0 {
                let piece = self.base + w * 64 + rest.trailing_zeros() as usize;
                rest &= rest - 1;
                if piece < first {
                    continue;
                }
                if piece > last {
                    return out;
                }
                let (lo, hi) = ((piece * PIECE).max(from), ((piece + 1) * PIECE).min(to));
                match out.last_mut() {
                    Some(run) if run.1 == lo => run.1 = hi,
                    _ => out.push((lo, hi)),
                }
            }
        }
        out
    }

    /// The next `bytes` of the widest range to look at, in turn: title
    /// address and bytes.
    fn turn(&mut self, bytes: usize) -> (usize, usize) {
        let at = if (self.from..self.to).contains(&self.next) { self.next } else { self.from };
        let end = at.saturating_add(bytes).min(self.to);
        self.next = if end >= self.to { self.from } else { end };
        (at, end - at)
    }
}

static COPIES: Mutex<Option<HashMap<u64, Wide>>> = Mutex::new(None);

/// Since the last frame-rate line: bytes of big ranges asked to be declared,
/// bytes declared of them, bytes looked at, pieces found newly written.
static COUNTS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Shaders may write `[address, address + len)` of `copy` (in the card's
/// memory, `len` of [`least`] or more): the runs of it to declare, or `None`
/// for all of it.
pub(crate) fn narrow(copy: &Arc<Shadow>, address: usize, len: usize) -> Option<Vec<(usize, usize)>> {
    let frame = crate::frame::current();
    let (start, _) = copy.span();
    let mut all = COPIES.lock().unwrap_or_else(|e| e.into_inner());
    let all = all.get_or_insert_with(HashMap::new);
    let wide = all
        .entry(copy.id())
        .or_insert_with(|| Wide::new(Arc::downgrade(copy), start as usize, address, address + len, frame));
    (wide.from, wide.to) = (wide.from.min(address), wide.to.max(address + len));
    COUNTS[0].fetch_add(len as u64, Relaxed);
    if wide.warming(frame) {
        COUNTS[1].fetch_add(len as u64, Relaxed);
        return None;
    }
    let runs = wide.runs(address, address + len);
    COUNTS[1].fetch_add(runs.iter().map(|r| (r.1 - r.0) as u64).sum(), Relaxed);
    Some(runs)
}

/// Whether `copy` has big ranges narrowed (its compares are noted).
pub(crate) fn is_wide(copy: &Arc<Shadow>) -> bool {
    COPIES.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|all| all.contains_key(&copy.id()))
}

/// The compare on the card found offsets `[lo, hi)` of `copy` changed.
pub(crate) fn found(copy: &Arc<Shadow>, lo: usize, hi: usize) {
    if lo >= hi {
        return;
    }
    let (start, _) = copy.span();
    let (from, to) = (start as usize + lo, start as usize + hi);
    let mut all = COPIES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(wide) = all.as_mut().and_then(|all| all.get_mut(&copy.id())) else {
        return;
    };
    let mut new = 0;
    for piece in from / PIECE..=(to - 1) / PIECE {
        if wide.note(piece) {
            new += 1;
        }
    }
    if new > 0 {
        COUNTS[3].fetch_add(new, Relaxed);
    }
}

/// Of a submission about to go to the card, which declares writes of the
/// copies in `declared`: the ranges of the other big ones to look at, once a
/// frame each (title address and bytes), as `crate::picked`'s.
pub(crate) fn look(declared: &[(Arc<Shadow>, Vec<(usize, usize)>)]) -> Vec<crate::picked::Range> {
    if !on() {
        return Vec::new();
    }
    let frame = crate::frame::current();
    let mut all = COPIES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(all) = all.as_mut() else {
        return Vec::new();
    };
    all.retain(|_, wide| wide.copy.strong_count() > 0);
    let mut out = Vec::new();
    for wide in all.values_mut() {
        if wide.looked == frame || wide.warming(frame) {
            continue;
        }
        let Some(copy) = wide.copy.upgrade() else {
            continue;
        };
        if declared.iter().any(|(declared, _)| Arc::ptr_eq(declared, &copy)) {
            continue;
        }
        let (at, bytes) = wide.turn(look_bytes());
        wide.looked = frame;
        if bytes > 0 {
            COUNTS[2].fetch_add(bytes as u64, Relaxed);
            out.push((copy, at, bytes));
        }
    }
    out
}

/// For the frame-rate line.
pub(crate) fn log(frames: f64) {
    if !on() {
        return;
    }
    let mb = |i: usize| COUNTS[i].swap(0, Relaxed) as f64 / frames / (1 << 20) as f64;
    let (asked, declared, looked) = (mb(0), mb(1), mb(2));
    let found = COUNTS[3].swap(0, Relaxed);
    let all = COPIES.lock().unwrap_or_else(|e| e.into_inner());
    let (copies, noted): (usize, usize) = all.as_ref().map_or((0, 0), |all| (all.len(), all.values().map(|w| w.count).sum()));
    tracing::info!(
        "big declared ranges per frame (VICTORY_WIDE_PIECES=1): {asked:.0} MB asked of {copies} copies, {declared:.1} MB declared, \
         {looked:.1} MB looked at in turn; {noted} pieces of 64 KiB found written in all, {found} new since the last line"
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wide(from: usize, to: usize) -> Wide {
        Wide::new(Weak::new(), from, from, to, 0)
    }

    /// Noted pieces come out as runs cut to the range asked, joined where they
    /// touch, and nothing else.
    #[test]
    fn noted_pieces_come_out_as_runs_of_the_range() {
        let start = 0x3_4310_0000usize;
        let mut w = wide(start, start + 200 * PIECE);
        for piece in [3usize, 4, 5, 9, 63, 64, 65, 130, 199] {
            assert!(w.note(start / PIECE + piece));
        }
        assert!(!w.note(start / PIECE + 4), "noted once");
        assert_eq!(w.count, 9);
        let p = |n: usize| start + n * PIECE;
        assert_eq!(
            w.runs(p(0), p(200)),
            [(p(3), p(6)), (p(9), p(10)), (p(63), p(66)), (p(130), p(131)), (p(199), p(200))]
        );
        // Cut to a range that begins and ends inside pieces.
        assert_eq!(w.runs(p(4) + 100, p(64) + 7), [(p(4) + 100, p(6)), (p(9), p(10)), (p(63), p(64) + 7)]);
        assert!(w.runs(p(10), p(63)).is_empty());
        assert!(w.runs(p(5), p(5)).is_empty());
        // Below the copy's first piece: nothing noted, nothing out.
        assert!(!w.note(start / PIECE - 1));
        assert!(w.runs(start - PIECE, start).is_empty());
    }

    /// The looks go through the widest range in turn and begin again at its
    /// start.
    #[test]
    fn looks_go_through_the_range_in_turn() {
        let start = 0x10_0000usize;
        let mut w = wide(start, start + 5 * PIECE);
        assert_eq!(w.turn(2 * PIECE), (start, 2 * PIECE));
        assert_eq!(w.turn(2 * PIECE), (start + 2 * PIECE, 2 * PIECE));
        assert_eq!(w.turn(2 * PIECE), (start + 4 * PIECE, PIECE));
        assert_eq!(w.turn(2 * PIECE), (start, 2 * PIECE));
        // The range grew: the next look goes on where it was.
        w.to = start + 8 * PIECE;
        assert_eq!(w.turn(10 * PIECE), (start + 2 * PIECE, 6 * PIECE));
    }

    /// A copy's big ranges are declared whole for its first frames.
    #[test]
    fn the_first_frames_declare_everything() {
        let mut w = wide(0, PIECE);
        w.first = 100;
        assert!(w.warming(100));
        assert!(w.warming(100 + warm() - 1));
        assert!(!w.warming(100 + warm()));
    }
}
