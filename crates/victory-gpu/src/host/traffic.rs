//! Diagnostics: which host copies' bytes cross the bus, and which way: per
//! copy (title address, bytes) what was sent up and what shaders wrote that
//! was fetched, a frame; and how many different 64 KiB pieces of it. Every
//! five seconds, the eight that move most. For placing resources: a copy whose
//! pieces are fetched every frame and never sent up is written by shaders
//! alone, and nobody but shaders may read it.

use std::collections::{HashMap, HashSet};
use std::sync::Mutex;

/// Of a copy, each way (up, fetched): bytes, and the pieces (64 KiB).
#[derive(Default)]
struct Moved {
    bytes: [u64; 2],
    pieces: [HashSet<u32>; 2],
}

pub(super) const UP: usize = 0;
pub(super) const FETCHED: usize = 1;

static MOVED: Mutex<Option<HashMap<(u64, u64), Moved>>> = Mutex::new(None);

/// Offsets `ranges` of the copy of `span` (title address, bytes) went `way`.
pub(super) fn moved(way: usize, span: (u64, u64), ranges: impl Iterator<Item = (usize, usize)>) {
    let mut all = MOVED.lock().unwrap_or_else(|e| e.into_inner());
    let m = all.get_or_insert_with(Default::default).entry(span).or_default();
    // (Thousands of runs lie in one piece, one after the other.)
    let mut last = u32::MAX;
    for (from, to) in ranges.filter(|r| r.0 < r.1) {
        m.bytes[way] += (to - from) as u64;
        let (first, end) = ((from >> 16) as u32, ((to - 1) >> 16) as u32);
        if (first, end) != (last, last) {
            m.pieces[way].extend(first..=end);
        }
        last = end;
    }
}

/// For the log, over `frames` frames.
pub(super) fn line(frames: f64) {
    let all = MOVED.lock().unwrap_or_else(|e| e.into_inner()).take().unwrap_or_default();
    let mut all: Vec<_> = all.into_iter().collect();
    all.sort_by_key(|(_, m)| std::cmp::Reverse(m.bytes[0] + m.bytes[1]));
    let mb = |b: u64| b as f64 / 1e6 / frames.max(1.0);
    let sum = |way: usize| all.iter().map(|(_, m)| m.bytes[way]).sum::<u64>();
    // Copies that only move one way.
    let only = |way: usize| all.iter().filter(|(_, m)| m.bytes[1 - way] == 0).map(|(_, m)| m.bytes[way]).sum::<u64>();
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-traffic-landings-in-title-memory-looked-at-by",
        {
            "value1" => format!("{:.1}", mb(crate::shadow::ECHO[0].swap(0, std::sync::atomic::Ordering::Relaxed))),
            "value2" => format!("{:.1}", mb(crate::shadow::ECHO[1].swap(0, std::sync::atomic::Ordering::Relaxed))),
        },
    );
    victory_i18n::log!(tracing::Level::INFO, "log-gpu-traffic-bytes-of-host-copies-over-the-bus",
        {
            "value1" => format!("{:.1}", mb(sum(UP))),
            "value2" => format!("{:.1}", mb(only(UP))),
            "value3" => format!("{:.1}", mb(sum(FETCHED))),
            "value4" => format!("{:.1}", mb(only(FETCHED))),
            "value5" => (all.len()).to_string(),
        },
    );
    for ((start, len), m) in all.into_iter().take(8) {
        let both = m.pieces[0].intersection(&m.pieces[1]).count();
        victory_i18n::log!(tracing::Level::INFO, "log-gpu-traffic-start-x-len-x-2-mb-up",
            {
                "start" => format!("{:#x}", start),
                "len" => format!("{:#x}", len),
                "value1" => format!("{:.2}", mb(m.bytes[0])),
                "value2" => (m.pieces[0].len()).to_string(),
                "value3" => format!("{:.2}", mb(m.bytes[1])),
                "value4" => (m.pieces[1].len()).to_string(),
                "both" => (both).to_string(),
            },
        );
    }
}
