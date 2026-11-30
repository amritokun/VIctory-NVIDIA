//! Write marks (off unless the host asks for them, [`set_view_marks`]): every store and
//! atomic a program makes through an unordered buffer view it takes from the
//! view heap (a table's, or one picked at an index) also sets a bit in the
//! host's bitmap, the root UAV `u<SLOT_VIEW_WRITES>`, so the host knows which
//! 64 KiB pages of title memory shaders wrote and need not compare all a
//! view could have written (`super::super::shader::SLOT_VIEW_MARKS` has the
//! contract).
//!
//! From VIctory cd94d353 ("shaders mark the pages they write through views;
//! copy-backs compare only those", which found 2.8 to 4.5 GB a frame
//! snapshotted and compared and 98 % of it unchanged) and what neonbyte1's
//! tree made of it since: the bitmap's dword is read first and the atomic
//! runs only for a bit still clear (3cb308dd), and of the lanes of a wave
//! with the same bit one marks (2b48889a). Here the table is indexed as the
//! stride tables are, by the title's slot, and the tables and the bitmap are
//! root views of [`super::super::shader::ROOT_CBV_SPACE`].
//!
//! Not marked: stores at computed addresses (`memory.rs`, which has its own
//! page notes), stores through root unordered views (no heap slot), and
//! texture stores.

use super::*;
use crate::emit::shader::{SLOT_STRIDES_COUNT, SLOT_TABLE_STRIDES, SLOT_VIEW_MARKS, SLOT_VIEW_WRITES, VIEW_MARK_NONE, VIEW_STRIDE_BITS, VIEW_WRITE_BITS};

#[cfg(test)]
thread_local! {
    /// [`view_marks_on`] for a test's thread alone.
    pub(crate) static VIEW_MARKS_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
    /// Test-only: every lane marks for itself, with no leader chosen, so a
    /// test on the card can compare both ways bit for bit.
    pub(crate) static MARK_LEAD_OFF: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Whether the host keeps the marks' table and bitmap ([`set_view_marks`]).
static VIEW_MARKS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The host says whether it keeps the table and the bitmap of write marks
/// (`SLOT_VIEW_MARKS`, `SLOT_VIEW_WRITES`) and binds them for a program that
/// names them. Off until it does: a program with the two root views and a
/// host that knows nothing of them reads and writes what is not there. Told
/// once, before anything is translated, as the widest wave is; it changes
/// what is emitted, so a cache of translations keys on it.
pub fn set_view_marks(on: bool) {
    VIEW_MARKS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// Whether stores through unordered buffer views from the heap set their
/// pages' bits in [`super::super::shader::SLOT_VIEW_WRITES`]
/// ([`set_view_marks`]; off by default).
pub fn view_marks_on() -> bool {
    #[cfg(test)]
    if let Some(on) = VIEW_MARKS_HERE.get() {
        return on;
    }
    VIEW_MARKS.load(std::sync::atomic::Ordering::Relaxed)
}

impl Lower<'_> {
    /// With [`view_marks_on`]: handle `h` is an unordered buffer view (DXIL
    /// kinds 10 to 12 with the UAV bit) at the title's heap slot `title`
    /// (before the raw twin), kept for [`Lower::mark_view_write`].
    pub(super) fn note_view(&mut self, h: V, title: V, sampler: bool, props: (u32, u32)) {
        let buffer_uav = matches!(props.0 & 0xff, 10..=12) && props.0 & 0x1000 != 0;
        if !sampler && buffer_uav && view_marks_on() {
            self.view_indices.insert(h, title);
        }
    }

    /// Dword `at / 4` of raw buffer `h`, and with `two` the next (`at` on 8
    /// bytes then).
    fn mark_dwords(&mut self, h: V, at: V, two: bool) -> (V, V) {
        let c = self.cur;
        let (iu, mask, align) = (self.s.m.undef(self.s.t.i32), self.s.m.i8(if two { 3 } else { 1 }), self.s.m.i32(if two { 8 } else { 4 }));
        let r = self.s.op(c, "rawBufferLoad.f32", Attr::ReadOnly, self.s.t.res_ret, 139, &[h, at, iu, mask, align]);
        let a = self.s.m.extract(c, r, 0);
        let a = self.as_int(a);
        if !two {
            return (a, a);
        }
        let b = self.s.m.extract(c, r, 1);
        (a, self.as_int(b))
    }

    /// The title's heap slot `index`, inside the host's tables whatever the
    /// program computed (lanes that do not run compute one too).
    fn mark_slot(&mut self, index: V) -> V {
        let last = self.s.m.i32(SLOT_STRIDES_COUNT - 1);
        let i32t = self.s.t.i32;
        let slot = self.s.op(self.cur, "binary.i32", Attr::ReadNone, i32t, 40, &[index, last]);
        self.s.m.tag(slot, Tag::Clamp);
        slot
    }

    /// The bytes per element of the typed buffer view handle `h` shows, by
    /// the host's table of strides (the tables' one: it asks nothing of the
    /// host but the table); `None` for a handle that is not marked.
    pub(super) fn marked_stride(&mut self, h: V) -> Option<V> {
        let index = *self.view_indices.get(&h)?;
        let slot = self.mark_slot(index);
        let c = self.cur;
        let two = self.s.m.i32(2);
        let at = self.s.m.bin(c, Bin::Shl, slot, two);
        let table = self.s.root_srv_handle(SLOT_TABLE_STRIDES);
        let (word, _) = self.mark_dwords(table, at, false);
        let bits = self.s.m.i32(VIEW_STRIDE_BITS);
        Some(self.s.m.bin(self.cur, Bin::And, word, bits))
    }

    /// Whether this lane sets mark bit `n`: lanes with the first active
    /// lane's bit leave it to that lane. Most lanes of a wave mark the same
    /// page, so one of them reads the bitmap, not 32. In pixel programs the
    /// lane that leads is the first that is no helper: a helper's writes are
    /// dropped.
    fn mark_lead(&mut self, n: V) -> Option<V> {
        #[cfg(test)]
        if MARK_LEAD_OFF.get() {
            return None;
        }
        self.s.flags |= flags::WAVE_OPS;
        let c = self.cur;
        let (i1, i32t) = (self.s.t.i1, self.s.t.i32);
        let (f, first) = if self.s.pixel {
            let helper = self.s.op(c, "isHelperLane.i1", Attr::ReadOnly, i1, 221, &[]);
            let lane = self.s.op(c, "waveGetLaneIndex", Attr::ReadNone, i32t, 111, &[]);
            // A helper's key is its lane with a high bit: the minimum is the
            // first non-helper, or (all helpers) a helper no lane matches,
            // still a lane to read at (writes there are dropped anyway).
            let flag = self.s.m.i32(1 << 30);
            let flagged = self.s.m.bin(c, Bin::Or, lane, flag);
            let key = self.s.m.select(c, helper, flagged, lane);
            // Operation 2, unsigned: the minimum.
            let (min, unsigned) = (self.s.m.i8(2), self.s.m.i8(1));
            let lead = self.s.op(c, "waveActiveOp.i32", Attr::NoUnwind, i32t, 119, &[key, min, unsigned]);
            let low = self.s.m.i32((1 << 30) - 1);
            let at = self.s.m.bin(c, Bin::And, lead, low);
            let f = self.s.op(c, "waveReadLaneAt.i32", Attr::NoUnwind, i32t, 117, &[n, at]);
            (f, self.s.m.cmp(c, pred::EQ, lane, lead))
        } else {
            let f = self.s.op(c, "waveReadLaneFirst.i32", Attr::NoUnwind, i32t, 118, &[n]);
            (f, self.s.op(c, "waveIsFirstLane", Attr::NoUnwind, i1, 110, &[]))
        };
        let differ = self.s.m.cmp(c, pred::NE, n, f);
        Some(self.s.m.bin(c, Bin::Or, differ, first))
    }

    /// Sets bit `n` of the bitmap: its dword is read first, and the atomic
    /// runs only for a bit still clear (most accesses find their page
    /// marked).
    fn mark_bit(&mut self, bitmap: V, n: V) {
        let c = self.cur;
        let k = |l: &mut Self, v: u32| l.s.m.i32(v);
        let (k5, k2, k31, one, zero) = (k(self, 5), k(self, 2), k(self, 31), k(self, 1), k(self, 0));
        let iu = self.s.m.undef(self.s.t.i32);
        let word = self.s.m.bin(c, Bin::LShr, n, k5);
        let word = self.s.m.bin(c, Bin::Shl, word, k2);
        let bit = self.s.m.bin(c, Bin::And, n, k31);
        let bit = self.s.m.bin(c, Bin::Shl, one, bit);
        let (old, _) = self.mark_dwords(bitmap, word, false);
        let set = self.s.m.bin(c, Bin::And, old, bit);
        let clear = self.s.m.cmp(c, pred::EQ, set, zero);
        let inner = self.begin_guarded(Some(clear));
        // Operation 2 is OR.
        let i32t = self.s.t.i32;
        self.s.op(self.cur, "atomicBinOp.i32", Attr::NoUnwind, i32t, 78, &[bitmap, k2, word, iu, iu, bit]);
        self.end_guarded(inner, &[]);
    }

    /// Marks the pages a write of `bytes` bytes at byte `x` of the unordered
    /// buffer view `h` touches, in the lanes `guard` lets through: the bits
    /// of its first and last byte, each set only where still clear. Nothing
    /// for a handle that is no view from the heap, or without
    /// [`view_marks_on`].
    pub(super) fn mark_view_write(&mut self, h: V, x: V, bytes: u32, guard: Option<V>) {
        let Some(&index) = self.view_indices.get(&h) else {
            return;
        };
        let k = |l: &mut Self, v: u32| l.s.m.i32(v);
        let slot = self.mark_slot(index);
        let table = self.s.root_srv_handle(SLOT_VIEW_MARKS);
        let c = self.cur;
        let three = k(self, 3);
        let at = self.s.m.bin(c, Bin::Shl, slot, three);
        let (base, phase) = self.mark_dwords(table, at, true);
        let none = k(self, VIEW_MARK_NONE);
        let valid = self.s.m.cmp(c, pred::NE, base, none);
        let active = match guard {
            Some(g) => self.s.m.bin(c, Bin::And, g, valid),
            None => valid,
        };
        let first = self.s.m.bin(c, Bin::Add, phase, x);
        let last = (bytes > 1).then(|| {
            let span = k(self, bytes - 1);
            self.s.m.bin(c, Bin::Add, first, span)
        });
        let (k16, cap) = (k(self, 16), k(self, VIEW_WRITE_BITS - 1));
        let mut bits = Vec::new();
        for byte in std::iter::once(first).chain(last) {
            let page = self.s.m.bin(c, Bin::LShr, byte, k16);
            let n = self.s.m.bin(c, Bin::Add, base, page);
            let over = self.s.m.cmp(c, pred::IUGT, n, cap);
            bits.push(self.s.m.select(c, over, cap, n));
        }
        let bitmap = self.s.root_uav_handle(SLOT_VIEW_WRITES);
        let outer = self.begin_guarded(Some(active));
        for (i, &n) in bits.iter().enumerate() {
            // The wave operations first, then the page: the lane's first in
            // the wave marks its page for the lanes with the same bit.
            let lead = self.mark_lead(n);
            let led = self.begin_guarded(lead);
            // A write of several bytes ends in its first page nearly always:
            // where the two bits are equal the second mark, and its load, is
            // left out whole.
            let other = if i == 1 {
                let diff = self.s.m.cmp(self.cur, pred::NE, n, bits[0]);
                self.begin_guarded(Some(diff))
            } else {
                None
            };
            self.mark_bit(bitmap, n);
            self.end_guarded(other, &[]);
            self.end_guarded(led, &[]);
        }
        self.end_guarded(outer, &[]);
    }
}
