//! A fly-through for testing (`VICTORY_MODMENU=1`; off by default, experimental): the player's
//! place is found in the title's memory by the player's own moves, then written while the
//! fly-through is on. Nothing of the title is known here, so the place is found as a trainer
//! finds it: memory that stays the same while the player stands still and changes when the
//! player has moved.
//!
//! Keys (read whatever window has the focus is the title's):
//! - F6: "I am standing still" (a scan);
//! - F7: "I have moved since the last scan" (a scan);
//! - F8: fly-through on or off, once the place is found;
//! - F9: forget everything and start again.
//! - With the fly-through on, the number pad moves along the world's axes: 8/2 and 4/6 on the
//!   ground plane, 9/3 up and down, with the right Ctrl four times as fast.
//!
//! What the tool says is a sound (one short: a scan began; two: it ended and more are needed;
//! three rising: the place is found; one low: nothing to do, or lost) and a line in
//! `modmenu.txt` beside the logs. First whole blocks of memory are compared by a hash, then,
//! when few are left, their values one by one.

use std::collections::HashMap;
use std::time::Duration;

use windows_sys::Win32::System::Diagnostics::Debug::{Beep, ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_IMAGE, MEMORY_BASIC_INFORMATION, PAGE_READWRITE, VirtualQuery,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

/// Bytes compared as one in the first phase.
const BLOCK: usize = 256;
/// Candidate blocks from which values are compared one by one.
const FEW_BLOCKS: usize = 60_000;
/// Candidate values from which the place is looked for among them.
const FEW_VALUES: usize = 6_000;
const NOISY: u8 = 1;
const CANDIDATE: u8 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Still,
    Moved,
}

/// A region's blocks: the hash of each at the last scan, and what is known of it.
struct Region {
    len: usize,
    hashes: Vec<u32>,
    flags: Vec<u8>,
}

#[derive(Default)]
struct Search {
    regions: HashMap<usize, Region>,
    scans: u32,
    moved_scans: u32,
    /// The second phase: addresses of `f32`s and their values at the last scan.
    values: Option<Vec<(usize, f32)>>,
}

fn read(address: usize, out: &mut [u8]) -> bool {
    let mut got = 0;
    // SAFETY: this process; `out` is ours; a range that is gone fails the call.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), address as _, out.as_mut_ptr().cast(), out.len(), &mut got) };
    ok != 0 && got == out.len()
}

fn write_f32(address: usize, value: f32) -> bool {
    let bytes = value.to_le_bytes();
    let mut put = 0;
    // SAFETY: this process; four bytes of ours; a range that is gone fails the call.
    unsafe { WriteProcessMemory(GetCurrentProcess(), address as _, bytes.as_ptr().cast(), 4, &mut put) != 0 }
}

fn read_f32(address: usize) -> Option<f32> {
    let mut bytes = [0u8; 4];
    read(address, &mut bytes).then(|| f32::from_le_bytes(bytes))
}

fn hash(block: &[u8]) -> u32 {
    let mut h = 0x9e37_79b9_7f4a_7c15u64;
    for word in block.chunks_exact(8) {
        h = (h ^ u64::from_le_bytes(word.try_into().unwrap())).wrapping_mul(0x0100_0000_01b3).rotate_left(23);
    }
    (h ^ (h >> 32)) as u32
}

/// The process's committed, writable memory that is no image: (base, length).
fn regions() -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut address = 0x1_0000usize;
    loop {
        // SAFETY: a plain query with a structure of ours.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(address as _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let (base, size) = (info.BaseAddress as usize, info.RegionSize);
        if info.State == MEM_COMMIT && info.Protect == PAGE_READWRITE && info.Type != MEM_IMAGE {
            found.push((base, size));
        }
        address = base.wrapping_add(size);
        if address <= base {
            break;
        }
    }
    found
}

/// Whether a value can be a coordinate of the world: a length that is no whole number.
fn like_a_coordinate(v: f32) -> bool {
    v.is_finite() && v.abs() >= 1.0 && v.abs() <= 60_000.0 && v.fract() != 0.0
}

/// One region's blocks hashed and judged against what the last scan knew of them (`old`).
fn scan_region(base: usize, len: usize, old: Option<Region>, kind: Kind, first: bool, first_moved: bool, buffer: &mut [u8]) -> Region {
    let blocks = len / BLOCK;
    let known = old.is_some();
    let mut region = old.unwrap_or_else(|| Region { len, hashes: vec![0; blocks], flags: vec![0; blocks] });
    let mut at = 0;
    while at < blocks * BLOCK {
        let piece = buffer.len().min(blocks * BLOCK - at);
        let ok = read(base + at, &mut buffer[..piece]);
        for (i, block) in buffer[..piece].chunks_exact(BLOCK).enumerate() {
            let index = at / BLOCK + i;
            if !ok {
                region.flags[index] = NOISY;
                continue;
            }
            let now = hash(block);
            let changed = now != region.hashes[index];
            region.hashes[index] = now;
            if first || !known {
                continue;
            }
            let flags = &mut region.flags[index];
            match kind {
                Kind::Still if changed => *flags = NOISY,
                Kind::Still => {}
                Kind::Moved if changed && *flags & NOISY == 0 && (first_moved || *flags & CANDIDATE != 0) => *flags |= CANDIDATE,
                Kind::Moved => *flags &= !CANDIDATE,
            }
        }
        at += piece;
    }
    region
}

impl Search {
    fn candidates(&self) -> usize {
        match &self.values {
            Some(values) => values.len(),
            None => self.regions.values().map(|r| r.flags.iter().filter(|f| **f & CANDIDATE != 0).count()).sum(),
        }
    }

    /// One scan of the first phase, over `regions`, on several threads: the whole of a title's
    /// memory is tens of gigabytes, and one thread took 108 s for it beside a running title.
    fn scan_blocks(&mut self, kind: Kind, regions: &[(usize, usize)]) {
        let first = self.scans == 0;
        let first_moved = kind == Kind::Moved && self.moved_scans == 0;
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
        // Regions dealt out by size, the largest first, each with what the last scan knew of it.
        let mut order: Vec<(usize, usize)> = regions.to_vec();
        order.sort_unstable_by_key(|r| std::cmp::Reverse(r.1));
        let mut shares: Vec<(usize, Vec<(usize, usize, Option<Region>)>)> = (0..threads).map(|_| (0, Vec::new())).collect();
        for (base, len) in order {
            let old = self.regions.remove(&base).filter(|r| r.len == len);
            let share = shares.iter_mut().min_by_key(|s| s.0).expect("at least one thread");
            share.0 += len;
            share.1.push((base, len, old));
        }
        let done: Vec<Vec<(usize, Region)>> = std::thread::scope(|scope| {
            let workers: Vec<_> = shares
                .into_iter()
                .map(|(_, share)| {
                    scope.spawn(move || {
                        let mut buffer = vec![0u8; 4 << 20];
                        share.into_iter().map(|(base, len, old)| (base, scan_region(base, len, old, kind, first, first_moved, &mut buffer))).collect()
                    })
                })
                .collect();
            workers.into_iter().map(|w| w.join().unwrap_or_default()).collect()
        });
        self.regions = done.into_iter().flatten().collect();
        self.scans += 1;
        if kind == Kind::Moved && !first {
            self.moved_scans += 1;
        }
    }

    /// From blocks to values, once few blocks are left.
    fn to_values(&mut self) {
        let mut values = Vec::new();
        let mut block = [0u8; BLOCK];
        for (&base, region) in &self.regions {
            for (index, _) in region.flags.iter().enumerate().filter(|(_, f)| **f & CANDIDATE != 0) {
                let at = base + index * BLOCK;
                if read(at, &mut block) {
                    for (i, c) in block.chunks_exact(4).enumerate() {
                        let v = f32::from_le_bytes([c[0], c[1], c[2], c[3]]);
                        if like_a_coordinate(v) {
                            values.push((at + i * 4, v));
                        }
                    }
                }
            }
        }
        values.sort_unstable_by_key(|v| v.0);
        self.regions = HashMap::new();
        self.values = Some(values);
    }

    fn scan_values(&mut self, kind: Kind) {
        let Some(values) = &mut self.values else { return };
        values.retain_mut(|(address, was)| {
            let Some(now) = read_f32(*address) else { return false };
            let moved = (now - *was).abs();
            *was = now;
            match kind {
                Kind::Still => moved < 0.01,
                Kind::Moved => moved > 0.2 && moved < 5_000.0 && like_a_coordinate(now),
            }
        });
        self.scans += 1;
        if kind == Kind::Moved {
            self.moved_scans += 1;
        }
    }

    fn scan(&mut self, kind: Kind) {
        if self.values.is_some() {
            self.scan_values(kind);
        } else {
            self.scan_blocks(kind, &regions());
            if self.moved_scans >= 1 && self.candidates() <= FEW_BLOCKS {
                self.to_values();
            }
        }
    }

    /// The places found: addresses of an x whose y (the next `f32`) is a candidate too, and
    /// that hold what most of them hold (the others are the camera's and the like).
    fn places(&self) -> Vec<usize> {
        let Some(values) = &self.values else { return Vec::new() };
        if values.len() > FEW_VALUES || self.moved_scans < 2 {
            return Vec::new();
        }
        let pairs: Vec<(usize, f32, f32)> =
            values.windows(2).filter(|w| w[1].0 == w[0].0 + 4).map(|w| (w[0].0, w[0].1, w[1].1)).collect();
        let near = |a: &(usize, f32, f32), b: &(usize, f32, f32)| (a.1 - b.1).abs() < 0.5 && (a.2 - b.2).abs() < 0.5;
        let Some(most) = pairs.iter().max_by_key(|p| pairs.iter().filter(|q| near(p, q)).count()) else { return Vec::new() };
        pairs.iter().filter(|p| near(most, p)).map(|p| p.0).collect()
    }
}

fn beep(tones: &[(u32, u32)]) {
    for &(hz, ms) in tones {
        // SAFETY: a plain call.
        unsafe { Beep(hz, ms) };
    }
}

fn down(vk: i32) -> bool {
    // SAFETY: a plain query.
    (unsafe { GetAsyncKeyState(vk) }) < 0
}

fn say(text: &str) {
    tracing::info!("modmenu: {text}");
    if let Some(dir) = std::env::var_os("LOCALAPPDATA") {
        let path = std::path::Path::new(&dir).join("victory").join("logs").join("modmenu.txt");
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() % 86_400);
        let line = format!("{:02}:{:02}:{:02} UTC  {text}\r\n", stamp / 3600, stamp / 60 % 60, stamp % 60);
        use std::io::Write;
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let _ = file.write_all(line.as_bytes());
        }
    }
}

fn work() {
    const F6: i32 = 0x75;
    let mut search = Search::default();
    let mut held = [false; 4];
    let mut flying: Option<(Vec<usize>, [f32; 3])> = None;
    let began = std::time::Instant::now();
    let trial: Option<u64> = std::env::var("VICTORY_MODMENU_TRIAL").ok().and_then(|v| v.trim().parse().ok());
    say("ready: F6 standing still, F7 after a move, F8 fly-through, F9 start again");
    loop {
        std::thread::sleep(Duration::from_millis(30));
        let mut pressed = [false; 4];
        for (i, was) in held.iter_mut().enumerate() {
            let now = down(F6 + i as i32);
            pressed[i] = now && !*was;
            *was = now;
        }
        // A trial without keys (`VICTORY_MODMENU_TRIAL=<s>`): a standing-still scan that many seconds after
        // the start and another 20 s later, to time the scans in a run nobody plays.
        if let Some(at) = trial {
            let since = began.elapsed().as_secs();
            if (since >= at && search.scans == 0) || (since >= at + 20 && search.scans == 1) {
                pressed[0] = true;
            }
        }
        if pressed[0] || pressed[1] {
            let kind = if pressed[0] { Kind::Still } else { Kind::Moved };
            flying = None;
            beep(&[(880, 70)]);
            let scan_began = std::time::Instant::now();
            search.scan(kind);
            let places = search.places();
            say(&format!(
                "scan {} ({kind:?}) in {:.1} s over {} MB: {} {} left, {} places",
                search.scans,
                scan_began.elapsed().as_secs_f32(),
                search.regions.values().map(|r| r.len).sum::<usize>() >> 20,
                search.candidates(),
                if search.values.is_some() { "values" } else { "blocks" },
                places.len()
            ));
            if places.is_empty() { beep(&[(880, 70), (880, 70)]) } else { beep(&[(660, 90), (880, 90), (1320, 160)]) }
        }
        if pressed[2] {
            let places = search.places();
            if flying.take().is_some() {
                say("fly-through off");
                beep(&[(880, 90), (440, 160)]);
            } else if let Some(at) = places.first().and_then(|&a| Some([read_f32(a)?, read_f32(a + 4)?, read_f32(a + 8)?])) {
                say(&format!("fly-through on at {at:?}, {} places written", places.len()));
                flying = Some((places, at));
                beep(&[(440, 90), (880, 160)]);
            } else {
                say("fly-through: the place is not found yet (F6 standing still, F7 after a move, several times)");
                beep(&[(220, 250)]);
            }
        }
        if pressed[3] {
            search = Search::default();
            flying = None;
            say("start again");
            beep(&[(220, 120), (220, 120)]);
        }
        if let Some((places, at)) = &mut flying {
            // Number pad: 8/2, 4/6, 9/3; right Ctrl: four times as fast.
            let step = if down(0xA3) { 2.0 } else { 0.5 };
            let axis = |plus: i32, minus: i32| (i32::from(down(plus)) - i32::from(down(minus))) as f32 * step;
            at[0] += axis(0x66, 0x64);
            at[1] += axis(0x68, 0x62);
            at[2] += axis(0x69, 0x63);
            let mut lost = 0;
            for &place in places.iter() {
                for (i, v) in at.iter().enumerate() {
                    lost += usize::from(!write_f32(place + i * 4, *v));
                }
            }
            if lost == places.len() * 3 {
                say("fly-through off: the place's memory is gone (F9, then find it again)");
                flying = None;
                beep(&[(220, 250)]);
            }
        }
    }
}

/// Starts the keys' thread when `VICTORY_MODMENU=1`.
pub fn start() {
    if !std::env::var_os("VICTORY_MODMENU").is_some_and(|v| v == "1") {
        return;
    }
    if let Err(error) = std::thread::Builder::new().name("victory-modmenu".into()).spawn(work) {
        tracing::warn!(%error, "modmenu: no thread");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stand-in for an entity: a counter that changes at every scan beside it would make its
    /// block noisy, so it is kept apart, as a title keeps a transform apart from its timers.
    #[repr(C, align(256))]
    struct Entity {
        place: [f32; 3],
        rest: [f32; 61],
    }

    #[test]
    fn a_place_is_found_by_standing_and_moving() {
        let mut entity = Box::new(Entity { place: [1234.5, -321.25, 17.75], rest: [0.0; 61] });
        let other = Box::new(Entity { place: [99.5, 98.5, 97.5], rest: [0.0; 61] });
        let at = entity.place.as_ptr() as usize;
        let only = [(at, 256usize), (other.place.as_ptr() as usize, 256usize)];
        let mut search = Search::default();
        search.scan_blocks(Kind::Still, &only);
        search.scan_blocks(Kind::Still, &only);
        entity.place = [1240.5, -318.25, 17.75];
        search.scan_blocks(Kind::Moved, &only);
        assert_eq!(search.candidates(), 1);
        search.to_values();
        assert_eq!(search.values.as_ref().unwrap().iter().map(|v| v.0).collect::<Vec<_>>(), vec![at, at + 4, at + 8]);
        search.scan_values(Kind::Still);
        entity.place = [1250.5, -310.25, 17.75];
        search.scan_values(Kind::Moved);
        // The height did not change: only x and y are left, and they are the place.
        assert_eq!(search.places(), vec![at]);
        assert!(write_f32(at + 8, 60.0));
        assert_eq!(entity.place[2], 60.0);
        drop(other);
    }
}
