//! Where the process's time goes: `VICTORY_PROFILE=<from>,<to>,<ms>,<file>`
//! samples the stacks of the busiest threads every `<ms>` milliseconds
//! between two times (seconds, as `VICTORY_STACKS`), and writes them counted
//! to `<file>` at the end (several of them, one after another, with `;`
//! between). A thread that waits is sampled like one that
//! runs: its top frame says which (`ntdll`'s system calls).
//!
//! The file: `thread <id> <start> <cpu ms> <samples> <name>`, then
//! `stack <thread> <phase> <count> <frame>;<frame>;...` (innermost first, as
//! `module+rva`), where the phase is what the caller's function says of the
//! frame at that moment. With `VICTORY_PROFILE_SPIN` ([`spin_range`]), then
//! `spin <thread> <ms into the window> <rdi> <rsi> <what the caller says>`
//! for each sample found in that loop. `VICTORY_PROFILE_EXIT=1` ends the
//! process once the last profile is written.

use std::collections::HashMap;
use std::io::Write;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HANDLE};
use windows_sys::Win32::System::Threading::{
    GetThreadTimes, OpenThread, THREAD_GET_CONTEXT, THREAD_QUERY_INFORMATION, THREAD_SUSPEND_RESUME,
};

use crate::crash::locate;
use crate::stacks::{frames_and_registers_of, name_of, other_threads, start_of};

/// What a profile describes of a spin it found a thread in: the address it
/// polls (`rdi`) and the value it waits for (`rsi`), as words.
pub type Spin = fn(u64, u64) -> String;

/// `VICTORY_PROFILE_SPIN=<module>+<from>-<to>` (offsets in that module, hex,
/// as `locate` names them): a loop that polls memory (`rdi`) for a value
/// (`rsi`) there. A sample of a thread whose instruction lies in it is
/// written as a `spin` line too, with what the caller's [`Spin`] says of
/// the two. The module is named: the title's own DLLs are mapped under
/// names like its image's. Absolute addresses.
fn spin_range() -> Option<(u64, u64)> {
    let text = std::env::var("VICTORY_PROFILE_SPIN").ok()?;
    let (module, range) = text.trim().rsplit_once('+')?;
    let (a, b) = range.split_once('-')?;
    let hex = |s: &str| u64::from_str_radix(s.trim().trim_start_matches("0x"), 16).ok();
    let wide: Vec<u16> = module.encode_utf16().chain(Some(0)).collect();
    // SAFETY: a NUL-terminated name; no reference is taken.
    let base = unsafe { windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(wide.as_ptr()) } as u64;
    if base == 0 {
        eprintln!("VIctory: VICTORY_PROFILE_SPIN names {module}, which is not loaded: no spins are looked for");
        return None;
    }
    let range = Some((base + hex(a)?, base + hex(b)?)).filter(|(a, b)| a < b);
    eprintln!("VIctory: spins looked for in {module} at {range:x?}");
    range
}

/// The threads sampled: those that ran most since they were last chosen.
const BUSIEST: usize = 28;
/// How often they are chosen anew.
const CHOOSE: Duration = Duration::from_secs(1);

/// What `VICTORY_PROFILE` says: from, to, every, the file.
fn asked(list: &str) -> Option<(Duration, Duration, Duration, String)> {
    let mut parts = list.splitn(4, ',');
    let mut seconds = || parts.next()?.trim().parse::<f64>().ok();
    let (from, to, ms) = (seconds()?, seconds()?, seconds()?);
    let of = |s: f64| Duration::try_from_secs_f64(s).ok();
    let file = parts.next()?.trim().to_string();
    Some((of(from)?, of(to)?, of(ms / 1000.0)?, file)).filter(|(a, b, ms, f)| a < b && !ms.is_zero() && !f.is_empty())
}

struct Thread {
    handle: HANDLE,
    start: String,
    name: String,
    /// Its processor time, 100 ns: at first, when last chosen, now.
    first: u64,
    last: u64,
    now: u64,
    samples: u64,
}

fn cpu(thread: HANDLE) -> u64 {
    // SAFETY: zeroed is a valid FILETIME, and the calls write them.
    let mut t: [FILETIME; 4] = unsafe { std::mem::zeroed() };
    let [a, b, c, d] = &mut t;
    // SAFETY: an open thread; the pointers are to the structures above.
    unsafe { GetThreadTimes(thread, a, b, c, d) };
    let of = |f: &FILETIME| u64::from(f.dwHighDateTime) << 32 | u64::from(f.dwLowDateTime);
    of(&t[2]) + of(&t[3])
}

/// Reads `VICTORY_PROFILE` and, if set, starts the thread that samples.
/// `phase` is asked at each round.
pub fn profile_on_schedule(phase: fn() -> u32, spin: Spin) {
    let Ok(list) = std::env::var("VICTORY_PROFILE") else {
        return;
    };
    let start = Instant::now();
    let all: Vec<_> = list.split(';').filter_map(asked).collect();
    std::thread::spawn(move || {
        for one in all {
            profile(one, start, phase, spin);
        }
        // `VICTORY_PROFILE_EXIT=1`: the run ends when the last profile is written.
        if std::env::var_os("VICTORY_PROFILE_EXIT").is_some_and(|v| v == "1") {
            eprintln!("VIctory: the profiles are written; ending the process (VICTORY_PROFILE_EXIT=1)");
            std::process::exit(0);
        }
    });
}

fn profile((from, to, every, file): (Duration, Duration, Duration, String), start: Instant, phase: fn() -> u32, spin: Spin) {
    let spins_at = spin_range();
    // thread, milliseconds into the profile, rdi, rsi, what `spin` says.
    let mut spins: Vec<(u32, f64, u64, u64, String)> = Vec::new();
    std::thread::sleep(from.saturating_sub(start.elapsed()));
    eprintln!("VIctory: the profile begins");
    let mut threads: HashMap<u32, Thread> = HashMap::new();
    let mut chosen: Vec<u32> = Vec::new();
    let mut counts: HashMap<(u32, u32, Vec<u64>), u64> = HashMap::new();
    let mut phases: HashMap<u32, u64> = HashMap::new();
    let mut choose_at = Instant::now();
    let mut rounds = 0u64;
    while start.elapsed() < to {
        let round = Instant::now();
        if round >= choose_at {
            choose_at = round + CHOOSE;
            choose(&mut threads, &mut chosen);
        }
        let phase = phase();
        *phases.entry(phase).or_default() += 1;
        for id in &chosen {
            if let Some(t) = threads.get_mut(id) {
                let (frames, _, [rdi, rsi]) = frames_and_registers_of(t.handle);
                if let (Some((lo, hi)), Some(&pc)) = (spins_at, frames.first()) {
                    if (lo..hi).contains(&pc) {
                        // (The thread runs again: the description may lock.)
                        let since = (Instant::now() - (start + from)).as_secs_f64() * 1e3;
                        spins.push((*id, since, rdi, rsi, spin(rdi, rsi)));
                    }
                }
                t.samples += 1;
                if !frames.is_empty() {
                    *counts.entry((*id, phase, frames)).or_default() += 1;
                }
            }
        }
        rounds += 1;
        std::thread::sleep(every.saturating_sub(round.elapsed()));
    }
    choose(&mut threads, &mut chosen);
    if let Err(e) = write(&file, &threads, &counts, &phases, rounds, &spins) {
        eprintln!("VIctory: the profile was not written: {e}");
    } else {
        eprintln!("VIctory: the profile is in {file}");
    }
}

/// Opens the threads that are new, and chooses the ones to sample.
fn choose(threads: &mut HashMap<u32, Thread>, chosen: &mut Vec<u32>) {
    for id in other_threads() {
        threads.entry(id).or_insert_with(|| {
            // SAFETY: opens a thread of our own process; kept open for the
            // profile's life, so the id stays its own.
            let handle =
                unsafe { OpenThread(THREAD_SUSPEND_RESUME | THREAD_GET_CONTEXT | THREAD_QUERY_INFORMATION, 0, id) };
            let first = if handle.is_null() { 0 } else { cpu(handle) };
            Thread {
                handle,
                start: if handle.is_null() { String::new() } else { locate(start_of(handle)) },
                name: if handle.is_null() { String::new() } else { name_of(handle) },
                first,
                last: first,
                now: first,
                samples: 0,
            }
        });
    }
    let mut ran: Vec<(u64, u32)> = Vec::new();
    for (&id, t) in threads.iter_mut().filter(|(_, t)| !t.handle.is_null()) {
        t.now = cpu(t.handle);
        ran.push((t.now - t.last, id));
        t.last = t.now;
    }
    ran.sort_unstable_by(|a, b| b.cmp(a));
    *chosen = ran.into_iter().take(BUSIEST).map(|(_, id)| id).collect();
}

fn write(
    file: &str,
    threads: &HashMap<u32, Thread>,
    counts: &HashMap<(u32, u32, Vec<u64>), u64>,
    phases: &HashMap<u32, u64>,
    rounds: u64,
    spins: &[(u32, f64, u64, u64, String)],
) -> std::io::Result<()> {
    let mut out = std::io::BufWriter::new(std::fs::File::create(file)?);
    writeln!(out, "rounds {rounds}")?;
    for (phase, n) in phases {
        writeln!(out, "phase {phase} {n}")?;
    }
    let mut names: HashMap<u64, String> = HashMap::new();
    for (id, t) in threads {
        writeln!(out, "thread {id} {} {} {} {}", t.start, (t.now - t.first) / 10_000, t.samples, t.name)?;
        if !t.handle.is_null() {
            // SAFETY: opened by `choose`.
            unsafe { CloseHandle(t.handle) };
        }
    }
    for ((id, phase, frames), n) in counts {
        write!(out, "stack {id} {phase} {n} ")?;
        for f in frames {
            let name = names.entry(*f).or_insert_with(|| locate(*f as usize));
            write!(out, "{name};")?;
        }
        writeln!(out)?;
    }
    for (id, ms, rdi, rsi, said) in spins {
        writeln!(out, "spin {id} {ms:.1} {rdi:#x} {rsi:#x} {said}")?;
    }
    out.flush()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_asked_is_read_whole_or_not_at_all() {
        assert_eq!(
            asked("150, 160.5,5,D:\\a b,c.txt"),
            Some((
                Duration::from_secs(150),
                Duration::from_millis(160_500),
                Duration::from_millis(5),
                "D:\\a b,c.txt".to_string()
            ))
        );
        assert_eq!(asked("150,160,5"), None);
        assert_eq!(asked("160,150,5,x"), None);
        assert_eq!(asked("a,160,5,x"), None);
        assert_eq!(asked("-1,160,5,x"), None);
        assert_eq!(asked("1,160,0,x"), None);
    }
}
