//! Benchmark: how the wide pool hands chunks to its threads.
//!
//! Four modes, run in turn within every pass (no drift between them):
//!
//! - **counter**: the threads take chunks from one shared counter, in order (switch off);
//! - **steal+cost**: shares of equal cost (prefix sum), stolen from when a thread runs dry;
//! - **lpt**: the shared counter over the chunks ordered by cost, highest first;
//! - **lpt+steal**: heaviest first, then shares of equal cost over that order, with stealing.
//!
//! Two kinds of job: **busy** (a wait of `cost * 20 us`, which isolates the scheduling) and
//! **copy** (a copy of `cost * 64 KiB` from a random place in 1 GiB into the thread's own
//! 4 MiB buffer, as a refresh is). Three costs: uniform, head-heavy, power law.
//!
//! One process has one thread count (`VICTORY_WIDE_THREADS`, read once), so the sweep over
//! threads is run by `experiments/steal/run-steal-bench.ps1`, which sets `VICTORY_BENCH_CSV`.
//! By hand: `cargo test --release -p victory-gpu --lib -- --ignored --nocapture steal_benchmark`.
//! `VICTORY_BENCH_PASSES=<n>` measured passes (200 unless set), `VICTORY_BENCH_LOAD=<n>` busy
//! threads beside, as the title's are.

use crate::shadow::{wide_each_scoped_by, wide_threads};
use std::cell::{Cell, RefCell};
use std::io::Write;
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::Instant;

const UNIT_US: u64 = 20;
const COPY_UNIT: usize = 64 << 10;
const HEAVY: u64 = 50;
const SEED: u64 = 0x5EED;
const SOURCE: usize = 1 << 30;
const SCRATCH: usize = 4 << 20;
const JOBS: [usize; 3] = [64, 512, 4096];
const WARMUP: usize = 20;
const SLOTS: usize = 64;

use crate::steal::Mode;

/// The modes compared, run in turn within every pass: `VICTORY_BENCH_MODES` (names joined by
/// commas), else the four of the second sweep. Every call gives the cost; the counter ignores it.
fn modes() -> &'static [Mode] {
    static MODES: OnceLock<Vec<Mode>> = OnceLock::new();
    let asked = || std::env::var("VICTORY_BENCH_MODES").unwrap_or_else(|_| "counter,steal+cost,lpt,lpt+steal".into());
    MODES.get_or_init(|| asked().split(',').map(|n| mode_named(n.trim())).collect())
}

fn mode_named(name: &str) -> Mode {
    let all = [Mode::Counter, Mode::CostShares, Mode::HeaviestFirst, Mode::HeaviestFirstShares, Mode::Auto];
    all.into_iter().find(|&m| mode_name(m) == name).unwrap_or_else(|| panic!("no mode named {name}"))
}

fn mode_name(mode: Mode) -> &'static str {
    match mode {
        Mode::Counter => "counter",
        Mode::CostShares => "steal+cost",
        Mode::HeaviestFirst => "lpt",
        Mode::HeaviestFirstShares => "lpt+steal",
        Mode::Auto => "auto",
    }
}

#[derive(Clone, Copy)]
enum Skew {
    Uniform,
    Head,
    Power,
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Busy,
    Copy,
}

/// xorshift64*, so every mode and every run sees the same jobs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// Costs of `n` jobs (units of `UNIT_US` or `COPY_UNIT`).
fn costs(skew: Skew, n: usize) -> Vec<u64> {
    match skew {
        Skew::Uniform => vec![1; n],
        Skew::Head => (0..n).map(|i| if i < n / 10 { HEAVY } else { 1 }).collect(),
        Skew::Power => shuffled_ranks(n).iter().map(|&r| (HEAVY / r as u64).max(1)).collect(),
    }
}

/// Ranks 1..=n in a seeded random order: the heavy jobs lie anywhere.
fn shuffled_ranks(n: usize) -> Vec<usize> {
    let (mut ranks, mut rng) = ((1..=n).collect::<Vec<_>>(), Rng(SEED));
    (1..n).rev().for_each(|i| ranks.swap(i, rng.below(i + 1)));
    ranks
}

/// 1 GiB of bytes the copy jobs read, written once so the pages are really there.
fn source() -> &'static [u8] {
    static SOURCE_BYTES: OnceLock<Vec<u8>> = OnceLock::new();
    SOURCE_BYTES.get_or_init(|| (0..SOURCE).map(|i| (i % 251) as u8).collect())
}

struct Jobs {
    kind: Kind,
    costs: Vec<u64>,
    /// Where each copy job reads from (a multiple of 4 KiB, inside the source).
    offsets: Vec<usize>,
    hits: Vec<AtomicU8>,
}

impl Jobs {
    fn new(kind: Kind, costs: Vec<u64>) -> Jobs {
        let mut rng = Rng(SEED);
        let place = |c: &u64| rng.below((SOURCE - *c as usize * COPY_UNIT) / 4096) * 4096;
        let offsets = if kind == Kind::Copy { costs.iter().map(place).collect() } else { Vec::new() };
        Jobs { kind, hits: costs.iter().map(|_| AtomicU8::new(0)).collect(), costs, offsets }
    }

    fn run(&self, i: usize) {
        self.hits[i].fetch_add(1, Ordering::Relaxed);
        match self.kind {
            Kind::Busy => busy(self.costs[i] * UNIT_US),
            Kind::Copy => copy(self.offsets[i], self.costs[i] as usize * COPY_UNIT),
        }
    }

    /// Every job ran once; the counts go back to 0.
    fn check_and_clear(&self) {
        let once = self.hits.iter().all(|h| h.swap(0, Ordering::Relaxed) == 1);
        assert!(once, "a job did not run exactly once");
    }
}

fn busy(us: u64) {
    let began = Instant::now();
    while (began.elapsed().as_micros() as u64) < us {
        std::hint::spin_loop();
    }
}

thread_local! {
    static SCRATCH_BUFFER: RefCell<Vec<u8>> = RefCell::new(vec![0u8; SCRATCH]);
}

fn copy(offset: usize, len: usize) {
    let from = &source()[offset..offset + len];
    SCRATCH_BUFFER.with(|buffer| buffer.borrow_mut()[..len].copy_from_slice(from));
    std::hint::black_box(len);
}

/// Time each thread spent in jobs, by thread slot (nanoseconds).
static BUSY_NS: [AtomicU64; SLOTS] = [const { AtomicU64::new(0) }; SLOTS];
static NEXT_SLOT: AtomicUsize = AtomicUsize::new(0);

thread_local! {
    static SLOT: Cell<usize> = const { Cell::new(usize::MAX) };
}

fn my_slot() -> usize {
    SLOT.with(|slot| {
        if slot.get() == usize::MAX {
            slot.set(NEXT_SLOT.fetch_add(1, Ordering::Relaxed) % SLOTS);
        }
        slot.get()
    })
}

/// Runs jobs `lo..hi` and adds their time to this thread's slot.
fn timed_chunk(jobs: &Jobs, lo: usize, hi: usize) {
    let began = Instant::now();
    (lo..hi).for_each(|i| jobs.run(i));
    BUSY_NS[my_slot()].fetch_add(began.elapsed().as_nanos() as u64, Ordering::Relaxed);
}

/// Longest thread time over the mean of all threads there are (idle ones count 0):
/// 1.0 is a perfect balance, 2.0 is a pass twice as long as it need be.
fn take_imbalance() -> f64 {
    let times: Vec<u64> = BUSY_NS.iter().map(|b| b.swap(0, Ordering::Relaxed)).collect();
    let mean = times.iter().sum::<u64>() as f64 / (wide_threads() + 1) as f64;
    *times.iter().max().unwrap_or(&0) as f64 / mean.max(1.0)
}

/// One pass in `mode`: microseconds and imbalance.
fn one_pass(jobs: &Jobs, mode: Mode) -> (f64, f64) {
    crate::steal::set_mode(Some(mode));
    let cost = |i: usize| jobs.costs[i];
    let started = Instant::now();
    wide_each_scoped_by(jobs.costs.len(), 1, Some(&cost), &|lo, hi| timed_chunk(jobs, lo, hi));
    let us = started.elapsed().as_secs_f64() * 1e6;
    jobs.check_and_clear();
    (us, take_imbalance())
}

/// All jobs on this thread, in order: the time of no parallelism (median of 5).
fn sequential_us(jobs: &Jobs) -> f64 {
    let mut took: Vec<f64> = (0..5)
        .map(|_| {
            let began = Instant::now();
            (0..jobs.costs.len()).for_each(|i| jobs.run(i));
            began.elapsed().as_secs_f64() * 1e6
        })
        .collect();
    // The jobs ran 5 times here: only the counts go back to 0, nothing is checked.
    jobs.hits.iter().for_each(|h| h.store(0, Ordering::Relaxed));
    median(&mut took)
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() / 2]
}

fn p90(v: &mut [f64]) -> f64 {
    v.sort_by(f64::total_cmp);
    v[v.len() * 9 / 10]
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

/// Warm-up, then `passes` passes with the modes in a rotating order.
fn measure(jobs: &Jobs, passes: usize) -> Vec<(Vec<f64>, Vec<f64>)> {
    let modes = modes();
    let mut got = vec![(Vec::new(), Vec::new()); modes.len()];
    for pass in 0..WARMUP + passes {
        for k in 0..modes.len() {
            let m = (pass + k) % modes.len();
            let (us, imbalance) = one_pass(jobs, modes[m]);
            if pass >= WARMUP {
                got[m].0.push(us);
                got[m].1.push(imbalance);
            }
        }
    }
    got
}

struct Config {
    kind: &'static str,
    skew: &'static str,
    jobs: usize,
}

/// One CSV line and one printed line per mode.
fn report(config: &Config, seq_us: f64, got: Vec<(Vec<f64>, Vec<f64>)>) {
    for (mode, (mut us, imbalance)) in modes().iter().zip(got) {
        let (med, p, avg) = (median(&mut us), p90(&mut us), mean(&us));
        let row = format!(
            "{},{},{},{},{},{},{},{:.1},{:.1},{:.1},{:.3},{:.1}",
            config.kind, config.skew, config.jobs, wide_threads(), wide_threads() + 1, load(), mode_name(*mode), med, p, avg, mean(&imbalance), seq_us
        );
        println!("{row}");
        append_csv(&row);
    }
}

const HEADER: &str = "kind,skew,jobs,wide_threads,participants,load,mode,median_us,p90_us,mean_us,imbalance,sequential_us";

fn append_csv(row: &str) {
    let Some(path) = std::env::var_os("VICTORY_BENCH_CSV") else {
        return;
    };
    let new = !std::path::Path::new(&path).exists();
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(path).expect("the CSV");
    if new {
        writeln!(file, "{HEADER}").expect("the CSV header");
    }
    writeln!(file, "{row}").expect("the CSV row");
}

fn load() -> usize {
    std::env::var("VICTORY_BENCH_LOAD").ok().and_then(|v| v.parse().ok()).unwrap_or(0)
}

fn passes() -> usize {
    std::env::var("VICTORY_BENCH_PASSES").ok().and_then(|v| v.parse().ok()).unwrap_or(200)
}

/// `load()` threads that keep busy until the returned flag is set.
fn start_load() -> (Arc<std::sync::atomic::AtomicBool>, Vec<std::thread::JoinHandle<()>>) {
    let stop = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let spin = |stop: Arc<std::sync::atomic::AtomicBool>| {
        std::thread::spawn(move || {
            let mut x = 0u64;
            while !stop.load(Ordering::Relaxed) {
                x = std::hint::black_box(x.wrapping_mul(31).wrapping_add(7));
            }
        })
    };
    let threads = (0..load()).map(|_| spin(stop.clone())).collect();
    (stop, threads)
}

#[test]
#[ignore = "benchmark"]
fn steal_benchmark() {
    let (stop, threads) = start_load();
    let kinds = [(Kind::Busy, "busy"), (Kind::Copy, "copy")];
    let skews = [(Skew::Uniform, "uniform"), (Skew::Head, "head"), (Skew::Power, "power")];
    for ((kind, kn), (skew, sn), n) in itertools(&kinds, &skews) {
        let jobs = Jobs::new(kind, costs(skew, n));
        let seq = sequential_us(&jobs);
        report(&Config { kind: kn, skew: sn, jobs: n }, seq, measure(&jobs, passes()));
    }
    crate::steal::set_mode(None);
    stop.store(true, Ordering::Relaxed);
    threads.into_iter().for_each(|t| t.join().unwrap());
}

/// Every (kind, skew, jobs) of the sweep.
fn itertools<'a>(
    kinds: &'a [(Kind, &'static str)],
    skews: &'a [(Skew, &'static str)],
) -> impl Iterator<Item = ((Kind, &'static str), (Skew, &'static str), usize)> + 'a {
    kinds.iter().flat_map(move |&k| skews.iter().flat_map(move |&s| JOBS.iter().map(move |&n| (k, s, n))))
}
