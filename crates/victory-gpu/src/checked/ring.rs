//! What was last recorded, to name the command when `Close` fails.
//!
//! Each recording thread keeps the last commands that went through the
//! guard's recorders, as the plain numbers the guard judged ([`Cmd`]): 512
//! barriers, 256 texture copies and resolves, 128 buffer copies, each kind
//! in a ring of its own so that a list's one bad copy is not pushed out by
//! the thousand barriers after it. An entry says which host list it went
//! into and whether it was recorded. Nothing is formatted and nothing is
//! allocated when a command is noted: a slot of some 200 bytes is
//! overwritten under a lock nobody else takes (16 ns,
//! `the_guard_costs_little`).
//!
//! When a list does not close, [`of`] gives its entries from every
//! thread's ring, in the order they were recorded, and
//! `crate::checked::replay` asks the runtime about each.
//! `VICTORY_CLOSE_RING=0` keeps nothing.

use super::{Cmd, Why};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
use std::sync::{Arc, Mutex, Weak};
use windows::Win32::Graphics::Direct3D12::ID3D12GraphicsCommandList;
use windows::core::Interface;

/// A command that went through a recorder.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Entry {
    /// The host list, by address.
    pub(crate) list: usize,
    /// Its place among all noted commands ([`now`]).
    pub(crate) seq: u64,
    /// Why the guard refused it, if it did.
    pub(crate) refused: Option<Why>,
    /// Whether it went into the list (a refused one does with the guard set
    /// to log only).
    pub(crate) recorded: bool,
    pub(crate) cmd: Cmd,
}

/// Slots per kind: barriers, texture copies and resolves, buffer copies.
pub(crate) const SLOTS: [usize; 3] = [512, 256, 128];

struct Ring {
    slots: [Box<[Option<Entry>]>; 3],
    next: [usize; 3],
}

/// Commands noted since the start.
static SEQ: AtomicU64 = AtomicU64::new(1);
/// Every live thread's ring.
static RINGS: Mutex<Vec<Weak<Mutex<Ring>>>> = Mutex::new(Vec::new());

thread_local! {
    static MINE: Arc<Mutex<Ring>> = {
        let ring = Arc::new(Mutex::new(Ring { slots: SLOTS.map(|n| vec![None; n].into_boxed_slice()), next: [0; 3] }));
        let mut all = RINGS.lock().unwrap_or_else(|e| e.into_inner());
        // The rings of threads that ended go here, when another begins.
        all.retain(|r| r.strong_count() > 0);
        all.push(Arc::downgrade(&ring));
        ring
    };
}

/// `VICTORY_CLOSE_RING`, read once: on unless `0`.
#[inline]
pub(crate) fn on() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("VICTORY_CLOSE_RING").is_none_or(|v| v != "0"))
}

/// The place the next noted command gets: a list notes it when it is reset,
/// and its recording's entries are the ones from there on.
pub(crate) fn now() -> u64 {
    SEQ.load(Relaxed)
}

fn kind(cmd: &Cmd) -> usize {
    match cmd {
        Cmd::CopyTexture { .. } | Cmd::Resolve { .. } => 1,
        Cmd::CopyBuffer { .. } => 2,
        _ => 0,
    }
}

/// Keeps `cmd` as the last thing that went (or did not go) into `list`.
#[inline]
pub(crate) fn note(list: &ID3D12GraphicsCommandList, cmd: &Cmd, refused: Option<Why>, recorded: bool) {
    if !on() {
        return;
    }
    let entry = Entry { list: list.as_raw() as usize, seq: SEQ.fetch_add(1, Relaxed), refused, recorded, cmd: *cmd };
    // (Not while the thread is ending.)
    let _ = MINE.try_with(|ring| {
        let mut ring = ring.lock().unwrap_or_else(|e| e.into_inner());
        let k = kind(cmd);
        let at = ring.next[k];
        ring.slots[k][at] = Some(entry);
        ring.next[k] = (at + 1) % SLOTS[k];
    });
}

/// The entries of the list at address `list` noted at `since` or later, from
/// every thread, in order; and for each kind, whether a ring that held some
/// has turned over since (older ones of the list may have been overwritten).
pub(crate) fn of(list: usize, since: u64) -> (Vec<Entry>, [bool; 3]) {
    let rings: Vec<_> = RINGS.lock().unwrap_or_else(|e| e.into_inner()).iter().filter_map(Weak::upgrade).collect();
    let mut found = Vec::new();
    let mut lost = [false; 3];
    for ring in rings {
        let ring = ring.lock().unwrap_or_else(|e| e.into_inner());
        for (k, slots) in ring.slots.iter().enumerate() {
            let before = found.len();
            found.extend(slots.iter().flatten().filter(|e| e.list == list && e.seq >= since).copied());
            // A ring the list recorded into that holds nothing as old as the
            // recording's start has turned over since.
            lost[k] |= found.len() > before && slots.iter().all(|e| e.is_some_and(|e| e.seq > since));
        }
    }
    found.sort_by_key(|e| e.seq);
    (found, lost)
}
