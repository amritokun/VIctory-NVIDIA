//! Measures what a page probe costs: the card's step planner asks whether the
//! bytes of every place it would take are all mapped, a page at a time
//! (`card_steps::mapped`), through the kernel (`ReadProcessMemory` on our own
//! process). This example says what such a probe costs, and what one read of
//! a whole place costs instead.
//!
//! `cargo run --release -p victory-gpu --example probe_cost`

use std::time::Instant;
use windows_sys::Win32::System::Diagnostics::Debug::ReadProcessMemory;
use windows_sys::Win32::System::Threading::GetCurrentProcess;

fn read(at: *const u8, dst: *mut u8, len: usize) -> bool {
    let mut done = 0usize;
    // SAFETY: the destination is our own memory of `len` bytes; the kernel
    // checks the source.
    unsafe { ReadProcessMemory(GetCurrentProcess(), at.cast(), dst.cast(), len, &mut done) != 0 }
}

fn main() {
    const SIZE: usize = 16 << 20;
    let mut mem = vec![7u8; SIZE];
    // Touch every page: a fresh large allocation's pages are zero pages until
    // written, and a probe of one would otherwise measure the fault too.
    for at in (0..SIZE).step_by(4096) {
        mem[at] = 1;
    }
    let base = mem.as_mut_ptr() as usize;
    let pages = SIZE / 4096;
    let mut one = [0u8; 1];
    let mut scratch = vec![0u8; 1 << 16];
    let mut next = 1usize;
    let mut pick = || {
        next = next.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        base + (next >> 20) % pages * 4096
    };
    let n = 20_000;
    let started = Instant::now();
    let mut seen = 0u64;
    for _ in 0..n {
        let at = pick();
        if read(at as *const u8, one.as_mut_ptr(), 1) {
            seen += u64::from(one[0]);
        }
    }
    let per = started.elapsed().as_nanos() as f64 / n as f64;
    println!("a 1-byte probe: {per:.0} ns  ({n} of them, {seen} bytes seen)");

    let started = Instant::now();
    let mut seen = 0u64;
    for _ in 0..n {
        let at = pick();
        if read(at as *const u8, scratch.as_mut_ptr(), 500) {
            seen += u64::from(scratch[0]);
        }
    }
    let per = started.elapsed().as_nanos() as f64 / n as f64;
    println!("a 500-byte read: {per:.0} ns  ({n} of them, {seen} bytes seen)");

    let started = Instant::now();
    let mut seen = 0u64;
    for _ in 0..n {
        let at = pick();
        if read(at as *const u8, scratch.as_mut_ptr(), 4096) {
            seen += u64::from(scratch[0]);
        }
    }
    let per = started.elapsed().as_nanos() as f64 / n as f64;
    println!("a 4096-byte read: {per:.0} ns  ({n} of them, {seen} bytes seen)");

    let started = Instant::now();
    let mut seen = 0u64;
    for _ in 0..n {
        let at = pick();
        if read(at as *const u8, scratch.as_mut_ptr(), 64 << 10) {
            seen += u64::from(scratch[0]);
        }
    }
    let per = started.elapsed().as_nanos() as f64 / n as f64;
    println!("a 64 KiB read: {per:.0} ns  ({n} of them, {seen} bytes seen)");
}
