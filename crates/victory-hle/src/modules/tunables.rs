//! The title's own detail settings, found in its memory while it runs
//! (`VICTORY_TUNE=<file>`): the title keeps the values of its `settings.xml` in a
//! structure whose texture-scale run (1, 0.25, 0.5, 1, 1, 1, 1, 1, 2, 4, 8, 16, 32 as
//! `f32`) is found nowhere else. Each line of the file is `<when s> <offset> <value>`:
//! from `<when>` seconds after the start, the `f32` at `<offset>` (in `f32`s, negative:
//! before the run) of every copy found is set to `<value>`. Without such lines the copies
//! are only found and written to the log with the values around them, which tells which
//! offset is which setting. Read and written through `ReadProcessMemory` and
//! `WriteProcessMemory` on this process, so that memory the title lets go meanwhile is a
//! failed call and not a fault.

use std::time::{Duration, Instant};

use windows_sys::Win32::System::Diagnostics::Debug::{ReadProcessMemory, WriteProcessMemory};
use windows_sys::Win32::System::Memory::{
    MEM_COMMIT, MEM_IMAGE, MEMORY_BASIC_INFORMATION, PAGE_GUARD, PAGE_READWRITE, VirtualQuery,
};
use windows_sys::Win32::System::Threading::GetCurrentProcess;

/// The run of texture scales that marks the structure; its first value is the global scale.
const MARK: [f32; 12] = [0.25, 0.5, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0];
/// Values shown before and after the mark's start.
const BEFORE: usize = 12;
const AFTER: usize = 44;

/// One line of the file: from `after`, the value at `offset` is `value`.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Set {
    after: Duration,
    offset: i64,
    value: f32,
}

fn parse(text: &str) -> Vec<Set> {
    text.lines()
        .filter_map(|line| {
            let mut words = line.split('#').next()?.split_whitespace();
            let after = Duration::from_secs_f64(words.next()?.parse().ok()?);
            let offset = words.next()?.parse().ok()?;
            let value = words.next()?.parse().ok()?;
            Some(Set { after, offset, value })
        })
        .collect()
}

fn mark_bytes() -> Vec<u8> {
    MARK.iter().flat_map(|v| v.to_le_bytes()).collect()
}

/// Where `needle` starts in `hay`, at multiples of four bytes.
fn find_all(hay: &[u8], needle: &[u8]) -> Vec<usize> {
    let mut found = Vec::new();
    let mut at = 0;
    while at + needle.len() <= hay.len() {
        if hay[at..at + needle.len()] == *needle {
            found.push(at);
        }
        at += 4;
    }
    found
}

fn read(address: usize, out: &mut [u8]) -> bool {
    let mut got = 0;
    // SAFETY: this process; `out` is ours; a range that is gone fails the call.
    let ok = unsafe { ReadProcessMemory(GetCurrentProcess(), address as _, out.as_mut_ptr().cast(), out.len(), &mut got) };
    ok != 0 && got == out.len()
}

/// The addresses of the mark's first `f32` (the one after the global scale) in the
/// process's private, writable memory.
fn scan() -> Vec<usize> {
    let needle = mark_bytes();
    let mut found = Vec::new();
    let mut buffer = vec![0u8; 4 << 20];
    let mut address = 0x1_0000usize;
    loop {
        // SAFETY: a plain query with a structure of ours.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        if unsafe { VirtualQuery(address as _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        let (base, size) = (info.BaseAddress as usize, info.RegionSize);
        if info.State == MEM_COMMIT && info.Protect == PAGE_READWRITE && info.Protect & PAGE_GUARD == 0 && info.Type != MEM_IMAGE {
            let mut at = base;
            while at < base + size {
                // Pieces overlap by the mark's length, so that one across two pieces is found.
                let len = buffer.len().min(base + size - at);
                if read(at, &mut buffer[..len]) {
                    found.extend(find_all(&buffer[..len], &needle).into_iter().map(|o| at + o));
                }
                if len < buffer.len() {
                    break;
                }
                at += len - needle.len();
            }
        }
        address = base + size;
        if address == 0 {
            break;
        }
    }
    found.sort_unstable();
    found.dedup();
    found
}

fn floats(address: usize, count: usize) -> Option<Vec<f32>> {
    let mut bytes = vec![0u8; count * 4];
    read(address, &mut bytes).then(|| bytes.chunks_exact(4).map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect())
}

fn work(sets: Vec<Set>) {
    let began = Instant::now();
    let mut told: Vec<usize> = Vec::new();
    loop {
        std::thread::sleep(Duration::from_secs(15));
        let since = began.elapsed();
        let scan_began = Instant::now();
        let found = scan();
        for &mark in &found {
            if !told.contains(&mark) {
                told.push(mark);
                let from = mark - BEFORE * 4;
                if let Some(values) = floats(from, BEFORE + AFTER) {
                    let text: Vec<String> = values.iter().enumerate().map(|(i, v)| format!("{}:{v}", i as i64 - BEFORE as i64)).collect();
                    tracing::info!(address = format_args!("{mark:#x}"), after_s = since.as_secs(), "tunables: the title's detail settings found; offset:value {}", text.join(" "));
                }
            }
            // Only a copy whose neighbours are the structure's (the global scale 1 before the run, the
            // motion blur limit 16 after it) is written: the run alone is also found in other data, and
            // values written there ended the title (run fouille-ecrit, 2026-11-28).
            let whole = floats(mark - 4, 1).is_some_and(|v| v[0] == 1.0) && floats(mark + 17 * 4, 1).is_some_and(|v| v[0] == 16.0);
            if !whole {
                continue;
            }
            for set in sets.iter().filter(|s| since >= s.after) {
                let at = (mark as i64 + set.offset * 4) as usize;
                let now = floats(at, 1).map(|v| v[0]);
                if now.is_some_and(|v| v != set.value) {
                    let bytes = set.value.to_le_bytes();
                    let mut put = 0;
                    // SAFETY: this process; four bytes of ours; a range that is gone fails the call.
                    let ok = unsafe { WriteProcessMemory(GetCurrentProcess(), at as _, bytes.as_ptr().cast(), 4, &mut put) };
                    tracing::info!(address = format_args!("{mark:#x}"), offset = set.offset, was = now, value = set.value, written = ok != 0, after_s = since.as_secs(), "tunables: a setting written");
                }
            }
        }
        tracing::info!(copies = found.len(), scan_ms = scan_began.elapsed().as_millis() as u64, after_s = since.as_secs(), "tunables: scan");
    }
}

/// Starts the search when `VICTORY_TUNE` names a file (which may be empty).
pub fn start() {
    let Some(path) = std::env::var_os("VICTORY_TUNE") else { return };
    let sets = parse(&std::fs::read_to_string(&path).unwrap_or_default());
    tracing::info!(file = %std::path::Path::new(&path).display(), sets = sets.len(), "tunables: the title's detail settings are looked for in its memory (VICTORY_TUNE)");
    if let Err(error) = std::thread::Builder::new().name("victory-tunables".into()).spawn(move || work(sets)) {
        tracing::warn!(%error, "tunables: no thread");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_and_marks() {
        assert_eq!(
            parse("# x\n30 -1 0.5\n 45.5 2 3 # y\nbad\n"),
            vec![Set { after: Duration::from_secs(30), offset: -1, value: 0.5 }, Set { after: Duration::from_secs_f64(45.5), offset: 2, value: 3.0 }]
        );
        let mut hay = vec![0u8; 8];
        hay.extend(mark_bytes());
        hay.extend([0u8; 6]);
        assert_eq!(find_all(&hay, &mark_bytes()), vec![8]);
        // In this process: a structure of ours is found and read back.
        let keep: Box<[f32; 14]> = Box::new([0.4, 1.0, 0.25, 0.5, 1.0, 1.0, 1.0, 1.0, 1.0, 2.0, 4.0, 8.0, 16.0, 32.0]);
        let mark = keep.as_ptr() as usize + 8;
        assert!(scan().contains(&mark));
        assert_eq!(floats(mark - 8, 2), Some(vec![0.4, 1.0]));
    }
}
