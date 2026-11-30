//! Synthetic card-steps recording and GPU costs. No title data is used.
//! Run only with the game closed:
//! `cargo test --locked --release -p victory-gpu --lib gather::bench -- --ignored --nocapture --test-threads=1`.
//! CPU time includes gather planning and the immutable job upload. GPU
//! timestamps include barriers, reads and one copy-out per job, but exclude
//! submission, the fence wait, query resolution and verification readbacks.

use super::super::record_with_gather;
use crate::host::{Host, HostList, host, transition};
use std::time::Instant;
use windows::Win32::Foundation::{CloseHandle, HANDLE, WAIT_OBJECT_0};
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};
use windows::core::Interface;

const RUNS: usize = 11;
const STRIDE: usize = 768;
const HEAD: usize = 256;
const CANARY: u8 = 0xa5;

#[derive(Clone, Copy, Debug)]
enum Mode { Copies, Gather, Guarded }

impl Mode {
    fn options(self, jobs: usize) -> (bool, usize) {
        match self {
            Self::Copies => (false, 1),
            Self::Gather => (true, 1),
            Self::Guarded => (true, jobs + 1),
        }
    }
}

struct Rig {
    queue: ID3D12CommandQueue,
    fence: ID3D12Fence,
    event: HANDLE,
    sent: u64,
    stamps: ID3D12QueryHeap,
    back: ID3D12Resource,
    frequency: f64,
}

impl Rig {
    fn new(host: &Host) -> Self {
        // SAFETY: plain object creation on the host device, with a private
        // queue/fence and a two-entry timestamp heap.
        unsafe {
            let queue: ID3D12CommandQueue = host.device.CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default()
            }).unwrap();
            let mut stamps = None;
            host.device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC {
                Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0,
            }, &mut stamps).unwrap();
            Self {
                frequency: queue.GetTimestampFrequency().unwrap() as f64,
                queue,
                fence: host.device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap(),
                event: CreateEventW(None, false, false, None).unwrap(),
                sent: 0,
                stamps: stamps.unwrap(),
                back: host.read_back_buffer(16).unwrap(),
            }
        }
    }

    fn execute(&mut self, host: &Host, list: &HostList) {
        list.close();
        // SAFETY: all referenced resources and the allocator remain held
        // through this private fence wait; no later run is recorded early.
        unsafe {
            self.queue.ExecuteCommandLists(&[Some(list.list.cast::<ID3D12CommandList>().unwrap())]);
            self.sent += 1;
            self.queue.Signal(&self.fence, self.sent).unwrap();
            self.fence.SetEventOnCompletion(self.sent, self.event).unwrap();
            assert_eq!(WaitForSingleObject(self.event, 30_000), WAIT_OBJECT_0, "gather benchmark timed out");
            assert_ne!(self.fence.GetCompletedValue(), u64::MAX, "gather benchmark lost the device");
            host.device.GetDeviceRemovedReason().unwrap();
        }
    }

    fn gpu_us(&self) -> f64 {
        let bytes = read(&self.back, 16);
        let begin = u64::from_le_bytes(bytes[..8].try_into().unwrap());
        let end = u64::from_le_bytes(bytes[8..16].try_into().unwrap());
        assert!(end > begin, "missing or invalid GPU timestamp pair");
        (end - begin) as f64 * 1e6 / self.frequency
    }
}

impl Drop for Rig {
    fn drop(&mut self) {
        // SAFETY: the event belongs to this rig; execute waits before returning.
        unsafe { let _ = CloseHandle(self.event); }
    }
}

fn read(buffer: &ID3D12Resource, len: usize) -> Vec<u8> {
    // SAFETY: callers have waited for this buffer's writes and supply its
    // allocated byte length. The temporary mapping is not retained.
    unsafe {
        let mut data = std::ptr::null_mut();
        buffer.Map(0, None, Some(&mut data)).unwrap();
        let out = std::slice::from_raw_parts(data.cast::<u8>(), len).to_vec();
        buffer.Unmap(0, None);
        out
    }
}

struct Fixture {
    sources: Vec<ID3D12Resource>,
    patterns: Vec<Vec<u8>>,
    between: ID3D12Resource,
    output: ID3D12Resource,
    list: HostList,
    jobs: usize,
    bytes: usize,
    width: usize,
    unaligned: bool,
}

impl Fixture {
    fn new(host: &Host, jobs: usize, bytes: usize, sources: usize, unaligned: bool) -> Self {
        let width = HEAD + jobs * STRIDE + 256;
        assert!(width <= super::super::BETWEEN as usize);
        let patterns: Vec<Vec<u8>> = (0..sources).map(|source| {
            (0..width).map(|i| (i.wrapping_mul(37) + (i >> 8) * 19 + source * 101) as u8).collect()
        }).collect();
        let list = host.new_list().unwrap();
        list.close();
        Self {
            sources: (0..sources).map(|_| host.uav_buffer(width as u64).unwrap()).collect(),
            patterns,
            between: host.uav_buffer(width as u64).unwrap(),
            output: host.uav_buffer(width as u64).unwrap(),
            list, jobs, bytes, width, unaligned,
        }
    }

    fn offset(&self, i: usize) -> usize { HEAD + i * STRIDE }

    fn initialise(&self, host: &Host, rig: &mut Rig) {
        let list = host.new_list().unwrap();
        let poison = vec![CANARY; self.width];
        let mut uploads = Vec::new();
        let source_buffers = self.sources.iter().zip(&self.patterns).map(|(b, p)| (b, p.as_slice()));
        for (buffer, bytes) in source_buffers.chain([(&self.between, poison.as_slice()), (&self.output, poison.as_slice())]) {
            let (upload, data) = host.upload_buffer(self.width as u64).unwrap();
            // SAFETY: fresh upload mapping and equal-sized buffers; the
            // upload is held until this initialization completes on the GPU.
            unsafe {
                std::ptr::copy_nonoverlapping(bytes.as_ptr(), data, self.width);
                list.list.CopyBufferRegion(buffer, 0, &upload, 0, self.width as u64);
                list.list.ResourceBarrier(&[transition(buffer, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COMMON)]);
            }
            uploads.push(upload);
        }
        rig.execute(host, &list);
        drop(uploads);
    }

    fn run(&self, host: &Host, rig: &mut Rig, mode: Mode, verify: bool) -> [f64; 2] {
        self.list.reset();
        let reads: Vec<_> = (0..self.jobs).map(|i| (
            &self.sources[i % self.sources.len()],
            (self.offset(i) + usize::from(self.unaligned)) as u64,
            self.offset(i) as u64, self.bytes as u64,
        )).collect();
        let writes: Vec<_> = (0..self.jobs).map(|i| (
            &self.output, self.offset(i) as u64, self.offset(i) as u64, self.bytes as u64,
        )).collect();
        let checks: Vec<_> = if verify {
            std::iter::once(&self.between).chain(std::iter::once(&self.output)).chain(&self.sources)
                .map(|buffer| (buffer, host.read_back_buffer(self.width as u64).unwrap())).collect()
        } else { Vec::new() };
        // SAFETY: the previous execution has completed. The pair encloses
        // the actual helper/copy commands, barriers and every copy-out.
        unsafe { self.list.list.EndQuery(&rig.stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0); }
        let (use_gather, min_jobs) = mode.options(self.jobs);
        let started = Instant::now();
        let gathered = record_with_gather(true, &self.list, &self.between, &reads, &writes, use_gather, min_jobs);
        let cpu_us = started.elapsed().as_secs_f64() * 1e6;
        assert_eq!(gathered, matches!(mode, Mode::Gather) && !self.unaligned,
            "{mode:?}: benchmark must prove which implementation was recorded");
        // SAFETY: open list and live timestamp/readback resources. Copy
        // readbacks follow the end timestamp, so they are not timed.
        unsafe {
            self.list.list.EndQuery(&rig.stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
            self.list.list.ResolveQueryData(&rig.stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, &rig.back, 0);
            for (buffer, back) in &checks {
                self.list.list.CopyBufferRegion(back, 0, *buffer, 0, self.width as u64);
            }
        }
        rig.execute(host, &self.list);
        let gpu_us = rig.gpu_us();
        if verify {
            let mut expected = vec![CANARY; self.width];
            for i in 0..self.jobs {
                let at = self.offset(i);
                let from = at + usize::from(self.unaligned);
                expected[at..at + self.bytes].copy_from_slice(&self.patterns[i % self.sources.len()][from..from + self.bytes]);
            }
            for (i, (_, back)) in checks.iter().enumerate() {
                let wanted = if i < 2 { &expected } else { &self.patterns[i - 2] };
                assert_eq!(read(back, self.width), *wanted, "{mode:?}: buffer {i} payload or canary mismatch");
            }
        }
        [cpu_us, gpu_us]
    }
}

fn median(samples: &[[f64; 2]], column: usize) -> f64 {
    let mut values: Vec<_> = samples.iter().map(|v| v[column]).collect();
    values.sort_by(f64::total_cmp);
    values[values.len() / 2]
}

#[test]
#[ignore = "native gather microbenchmark: close the game; run alone with --ignored --nocapture"]
fn native_gather_recording_and_gpu_costs() {
    let Some(host) = host() else { eprintln!("no host GPU"); return };
    let mut rig = Rig::new(host);
    // Verify actual native execution, full payloads, untouched padding and
    // untouched sources after independently poisoning each implementation.
    for unaligned in [false, true] {
        let fixture = Fixture::new(host, 128, if unaligned { 65 } else { 128 }, 2, unaligned);
        for mode in [Mode::Copies, Mode::Gather, Mode::Guarded] {
            fixture.initialise(host, &mut rig);
            fixture.run(host, &mut rig, mode, true);
        }
    }
    eprintln!("card gather: CPU includes planning/upload; GPU is timestamp time including barriers and one copy-out/job; {RUNS} alternating repeats, medians in us");
    for jobs in [128, 512, 2048] {
        for bytes in [64, 128, 256, 512] {
            for sources in [1, 2] {
                let fixture = Fixture::new(host, jobs, bytes, sources, false);
                fixture.initialise(host, &mut rig);
                let modes = [Mode::Copies, Mode::Gather, Mode::Guarded];
                // Warm both PSO/driver and list upload pools before timing.
                for _ in 0..2 {
                    for mode in modes { fixture.run(host, &mut rig, mode, false); }
                }
                let mut samples: [Vec<[f64; 2]>; 3] = std::array::from_fn(|_| Vec::with_capacity(RUNS));
                for round in 0..RUNS {
                    for step in 0..3 {
                        let i = if round % 2 == 0 { step } else { 2 - step };
                        samples[i].push(fixture.run(host, &mut rig, modes[i], false));
                    }
                }
                eprintln!("  jobs={jobs:4} bytes={bytes:3} sources={sources}: CPU copy={:.2} gather={:.2} guarded={:.2}; GPU copy={:.2} gather={:.2} guarded={:.2}",
                    median(&samples[0], 0), median(&samples[1], 0), median(&samples[2], 0),
                    median(&samples[0], 1), median(&samples[1], 1), median(&samples[2], 1));
            }
        }
    }
    assert_eq!(host.log_messages(), None);
}

fn admission_reads<'a>(
    sources: &'a [ID3D12Resource],
    keys: &[usize],
) -> Vec<(&'a ID3D12Resource, u64, u64, u64)> {
    keys.iter().enumerate().map(|(i, &key)| (&sources[key], 0, i as u64 * 4, 4)).collect()
}

#[test]
fn prepare_source_admission_preserves_boundaries_and_complete_plans() {
    let Some(host) = host() else { eprintln!("no host GPU"); return };
    let sources: Vec<_> = (0..3).map(|_| host.uav_buffer(4096).unwrap()).collect();
    let between = host.uav_buffer(4096).unwrap();
    let list = host.new_list().unwrap();
    let cases = [
        ("empty", Vec::new(), 32, false),
        ("zero minimum", vec![0], 0, true),
        ("one minimum", vec![0], 1, true),
        ("too few", vec![0; 31], 32, false),
        ("one source boundary", vec![0; 32], 32, true),
        ("second source too early", (0..32).map(|i| i % 2).collect(), 32, false),
        ("two source short", (0..63).map(|i| i % 2).collect(), 32, false),
        ("two source boundary", (0..64).map(|i| i % 2).collect(), 32, true),
        ("uneven accepted", [vec![0; 63], vec![1]].concat(), 32, true),
        ("third source too late", [vec![0; 62], vec![1, 2]].concat(), 32, false),
    ];
    for (label, keys, minimum, accepted) in cases {
        let reads = admission_reads(&sources, &keys);
        let late = super::with_late_source_admission(true, || super::prepare(&list, &between, &reads, minimum));
        let early = super::with_late_source_admission(false, || super::prepare(&list, &between, &reads, minimum));
        assert_eq!(late.is_some(), accepted, "{label}: baseline route");
        assert_eq!(early.is_some(), accepted, "{label}: early route");
        assert_eq!(late.as_ref().map(|p| &p.plan), early.as_ref().map(|p| &p.plan), "{label}: complete plan");
        let ids = |p: &super::Prepared| p.sources.iter().map(|source| source.as_raw()).collect::<Vec<_>>();
        assert_eq!(late.as_ref().map(ids), early.as_ref().map(ids), "{label}: first-source order and held resources");
    }
    // Passing the density gate does not bypass any later validity guard.
    let mut reads = admission_reads(&sources, &[0; 32]);
    reads[31].1 = 1;
    for late in [true, false] {
        assert!(super::with_late_source_admission(late, || super::prepare(&list, &between, &reads, 32)).is_none(), "unaligned input still refuses the whole level");
    }
    list.close();
}

fn admission_batch(
    list: &HostList,
    between: &ID3D12Resource,
    reads: &[(&ID3D12Resource, u64, u64, u64)],
    late: bool,
    collect_only: bool,
) -> f64 {
    const CALLS: usize = 512;
    super::with_late_source_admission(late, || {
        let started = Instant::now();
        for _ in 0..CALLS {
            if collect_only {
                let collected = super::collect_sources(std::hint::black_box(reads), std::hint::black_box(32));
                assert!(collected.is_some());
                drop(std::hint::black_box(collected));
            } else {
                assert!(super::prepare(std::hint::black_box(list), std::hint::black_box(between),
                    std::hint::black_box(reads), std::hint::black_box(32)).is_none());
            }
        }
        started.elapsed().as_secs_f64() * 1e9 / CALLS as f64
    })
}

#[test]
#[ignore = "CPU gather preparation benchmark; authored D3D resources, no GPU commands submitted"]
fn rejected_prepare_and_accepted_collector_cpu_costs() {
    let Some(host) = host() else { eprintln!("no host GPU"); return };
    let sources: Vec<_> = (0..64).map(|_| host.uav_buffer(4096).unwrap()).collect();
    let between = host.uav_buffer(4096).unwrap();
    let list = host.new_list().unwrap();
    eprintln!("gather admission CPU ns/call: actual prepare for refused levels; source collection only for accepted controls; 512 calls/batch, {RUNS} alternating batches; no GPU submission or FPS claim");
    for (label, jobs, count, late_sources, collect_only) in [
        ("existing tiny refusal", 8usize, 4usize, false, false),
        ("32 reads / 2 sources", 32, 2, false, false),
        ("512 reads / 64 sources", 512, 64, false, false),
        ("512 reads / 64 sources, late new", 512, 64, true, false),
        ("accepted 512 / 16 collector", 512, 16, false, true),
    ] {
        let keys: Vec<_> = (0..jobs).map(|i| {
            if late_sources { i.saturating_sub(jobs - count) } else { i % count }
        }).collect();
        let reads = admission_reads(&sources, &keys);
        let expected = collect_only;
        assert_eq!(super::plan(
            &reads.iter().enumerate().map(|(i, r)| super::Read { source: keys[i], offset: r.1, at: r.2, len: r.3 }).collect::<Vec<_>>(),
            &sources.iter().map(super::buffer).collect::<Vec<_>>(), super::buffer(&between), 32,
        ).is_some(), expected, "{label}: independent full-planner route");
        for late in [true, false] {
            admission_batch(&list, &between, &reads, late, collect_only);
        }
        let mut samples = Vec::with_capacity(RUNS);
        for round in 0..RUNS {
            let mut values = [0.0; 2];
            for mode in if round % 2 == 0 { [0, 1] } else { [1, 0] } {
                values[mode] = admission_batch(&list, &between, &reads, mode == 0, collect_only);
            }
            samples.push(values);
        }
        let (late, early) = (median(&samples, 0), median(&samples, 1));
        eprintln!("{label}: late={late:.1} early={early:.1} ns/call, early/late={:.5}", early / late);
    }
    list.close();
}
