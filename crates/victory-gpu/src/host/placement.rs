//! What a submission costs by where a title buffer's host copy lies, through
//! the code a submission of the title goes through: the copy found
//! (`crate::shadow::find`), its refresh from title memory, a list that reads
//! all of it and writes a declared part of it, sent as a flight
//! (`Host::execute_own`) and settled. A measurement, not a check: ignored by
//! default. Run it with
//! `cargo test -p victory-gpu --release --lib host::placement -- --ignored --nocapture`.
//! It needs no title files: the title memory is the test's own.
//!
//! `host::bus` says what the bus costs a shader. This says what a placement
//! costs a submission, the preparing with it: the pages taken from title
//! memory, what goes up to the card, the passes, and what comes back. Each
//! placement is a setting read once, so each runs in a process of its own.
//!
//! The frame it stands for: a buffer of 64 MiB that the title's CPU writes
//! pages of before each submission (a few, then many), that a pass reads
//! whole, and of which shaders write the first 4 MiB. And the same buffer
//! with no shader writing it, in memory as the title has it and in memory it
//! made read-only to the card (`VICTORY_RO_BAR`).

use super::*;
use windows::Win32::System::Threading::{CreateEventW, WaitForSingleObject};

/// The title buffer.
const LEN: usize = 64 << 20;
/// What shaders are declared to write, from its start.
const WRITTEN: usize = 4 << 20;
/// Pages of 4 KiB the title writes before each submission, past [`WRITTEN`]:
/// a few, and many.
const PAGES: [usize; 2] = [256, 4096];
/// Submissions timed, after [`WARM`] that are not.
const ROUNDS: usize = 16;
const WARM: usize = 4;

/// The settings `victory play` starts the title with that bear on copies
/// (`apps/victory/src/play.rs`), and the relay, which tests run without.
const BASE: &[(&str, &str)] = &[
    ("VICTORY_RELAY", "2"),
    ("VICTORY_RELAY_COPY", "1"),
    ("VICTORY_WIDE_BACK", "1"),
    ("VICTORY_CARD_REHASH_RUNS", "1"),
    ("VICTORY_JOIN_COPIES", "1"),
    ("VICTORY_CARD_BUFFERS_MIN_KB", "64"),
];

/// A placement: its name, what the title memory is (`plain`; `wc`,
/// write-combined; `quiet`, plain, and no shader writes it; `ro`, read-only
/// to the card, which no shader writes; `ring`, read-only to the card past
/// the part shaders write), and the settings that make it.
const PLACEMENTS: &[(&str, &str, &[(&str, &str)])] = &[
    ("the PC's memory, one side", "plain", &[("VICTORY_CARD_BUFFERS", "0")]),
    ("the card's memory, two sides", "plain", &[]),
    (
        "two sides, write-combined: writes left on the card",
        "wc",
        &[("VICTORY_WC_NO_BACK", "1"), ("VICTORY_WC_NO_BACK_MIN_KB", "1024")],
    ),
    (
        "card memory the CPU maps, one side (write-combined)",
        "wc",
        &[("VICTORY_WC_NO_BACK", "1"), ("VICTORY_WC_NO_BACK_MIN_KB", "1024"), ("VICTORY_WC_BAR", "1")],
    ),
    ("no shader writes it: two sides", "quiet", &[]),
    ("read-only to the card: two sides", "ro", &[]),
    ("read-only to the card: card memory the CPU maps, one side", "ro", &[("VICTORY_RO_BAR", "1")]),
    ("read-only to the card: the PC's memory, one side", "ro", &[("VICTORY_CARD_BUFFERS", "0")]),
    ("read-only to the card: in place, no copy", "ro", &[("VICTORY_CARD_BUFFERS", "0"), ("VICTORY_RO_INPLACE", "1")]),
    ("read-only to the card past what shaders write: two sides", "ring", &[]),
    ("the same, that part in tiles the CPU maps", "ring", &[("VICTORY_RO_TILES", "1")]),
];

const CHILD: &str = "VICTORY_PLACEMENT_CHILD";

const SHADER: &str = r#"
#define RS "SRV(t0), UAV(u0), RootConstants(num32BitConstants=3, b0)"
ByteAddressBuffer from : register(t0);
RWByteAddressBuffer to : register(u0);
cbuffer c : register(b0) { uint row; uint stores; uint seed; };
[RootSignature(RS)]
[numthreads(64, 1, 1)]
void main(uint3 id : SV_DispatchThreadID) {
    uint thread = id.x + id.y * row;
    uint at = thread * 64;
    if (stores != 0) {
        uint4 v = uint4(thread, at, ~thread, 0x9e3779b9u * thread) ^ seed;
        to.Store4(at, v);
        to.Store4(at + 16, v.yzwx);
        to.Store4(at + 32, v.zwxy);
        to.Store4(at + 48, v.wxyz);
    } else {
        uint4 v = from.Load4(at) ^ from.Load4(at + 16) ^ from.Load4(at + 32) ^ from.Load4(at + 48);
        to.Store((thread & 0x3fff) * 4, v.x ^ v.y ^ v.z ^ v.w);
    }
}
"#;

/// The first dword a storing thread leaves at the start of its 64 bytes.
fn stored(thread: u32, seed: u32) -> u32 {
    thread ^ seed
}

/// Title memory of the test's own, write-watched as the title's is.
fn title_memory() -> &'static mut [u8] {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, VirtualAlloc};
    const WRITE_WATCH: u32 = 0x20_0000;
    // SAFETY: memory of our own, never freed.
    unsafe {
        let base = VirtualAlloc(std::ptr::null(), LEN, MEM_RESERVE | MEM_COMMIT | WRITE_WATCH, PAGE_READWRITE).cast::<u8>();
        assert!(!base.is_null());
        std::slice::from_raw_parts_mut(base, LEN)
    }
}

/// A queue of the test's own, for looking at the card's side with nothing
/// in the air.
struct Look {
    queue: ID3D12CommandQueue,
    allocator: ID3D12CommandAllocator,
    list: ID3D12GraphicsCommandList,
    fence: ID3D12Fence,
    event: HANDLE,
    sent: u64,
    to: ID3D12Resource,
    data: *mut u8,
}

impl Look {
    fn new(host: &Host) -> Option<Look> {
        let (to, data) = host.shared_buffer_now(1 << 16)?;
        // SAFETY: plain object creation on the host's device.
        unsafe {
            let device = &host.device;
            let queue: ID3D12CommandQueue = device
                .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC { Type: D3D12_COMMAND_LIST_TYPE_DIRECT, ..Default::default() })
                .ok()?;
            let allocator: ID3D12CommandAllocator = device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).ok()?;
            let list: ID3D12GraphicsCommandList = device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).ok()?;
            list.Close().ok()?;
            Some(Look {
                queue,
                allocator,
                list,
                fence: device.CreateFence(0, D3D12_FENCE_FLAG_NONE).ok()?,
                event: CreateEventW(None, false, false, None).ok()?,
                sent: 0,
                to,
                data,
            })
        }
    }

    /// The 16 bytes at offset `at` of `buffer`, as the card holds them.
    fn at(&mut self, buffer: &ID3D12Resource, at: usize) -> [u8; 16] {
        // SAFETY: the list's last run was waited for; live buffers; nothing
        // else uses `buffer` now (the caller settled); the mapping is ours.
        unsafe {
            self.allocator.Reset().unwrap();
            self.list.Reset(&self.allocator, None).unwrap();
            self.list.CopyBufferRegion(&self.to, 0, buffer, at as u64, 16);
            self.list.Close().unwrap();
            self.queue.ExecuteCommandLists(&[Some(self.list.cast().unwrap())]);
            self.sent += 1;
            self.queue.Signal(&self.fence, self.sent).unwrap();
            self.fence.SetEventOnCompletion(self.sent, self.event).unwrap();
            WaitForSingleObject(self.event, 60_000);
            self.data.cast::<[u8; 16]>().read_unaligned()
        }
    }
}

/// One placement, in this process, of title memory of `kind`
/// ([`PLACEMENTS`]), the title writing `pages` pages before each submission:
/// prints its line for [`placements`].
fn child(kind: &str, pages: usize) {
    // Whether shaders write the first `WRITTEN` bytes.
    let written = matches!(kind, "plain" | "wc" | "ring");
    let Some(host) = host() else {
        println!("placement-result: no host GPU");
        return;
    };
    let title = title_memory();
    let start = title.as_ptr() as usize;
    for (i, b) in title.iter_mut().enumerate() {
        *b = i as u8;
    }
    match kind {
        "wc" => crate::shadow::title_memory_write_combined(start, LEN),
        "ro" => crate::shadow::title_memory_gpu_readonly(start, LEN),
        // What the title's CPU writes and shaders do not: all past what they write.
        "ring" => crate::shadow::title_memory_gpu_readonly(start + WRITTEN, LEN - WRITTEN),
        _ => {}
    }
    crate::shadow::register(0x9a9a, start as u64, LEN as u64);
    let shadow = crate::shadow::find(start as u64, 64).expect("a copy");
    let code = compile(SHADER, windows::core::s!("main"), windows::core::s!("cs_5_1")).expect("the shader");
    // SAFETY: plain object creation; the shader's bytes hold its root
    // signature.
    let (root, pipeline) = unsafe {
        let root: ID3D12RootSignature = host.device.CreateRootSignature(0, &code).unwrap();
        let pipeline: ID3D12PipelineState = host
            .device
            .CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC {
                pRootSignature: std::mem::transmute_copy(&root),
                CS: D3D12_SHADER_BYTECODE { pShaderBytecode: code.as_ptr().cast(), BytecodeLength: code.len() },
                ..Default::default()
            })
            .unwrap();
        (root, pipeline)
    };
    let small = host.uav_buffer(1 << 16).unwrap();
    let mut look = Look::new(host).unwrap();
    let mut random = 0x2545_f491_4f6c_dd1du64;
    let mut next = move |below: usize| {
        random ^= random << 13;
        random ^= random >> 7;
        random ^= random << 17;
        (random % below as u64) as usize
    };
    let (mut recording, mut preparing, mut settling) = (Vec::new(), Vec::new(), Vec::new());
    let (mut landed, mut sent_up) = (0, 0);
    let mut lists = Vec::new();
    for round in 0..WARM + ROUNDS {
        let seed = 0x0101_0101u32.wrapping_mul(round as u32 + 1);
        // The title's CPU writes, past what shaders write.
        let mut last = 0;
        for _ in 0..pages {
            let page = WRITTEN / 4096 + next((LEN - WRITTEN) / 4096);
            title[page * 4096..(page + 1) * 4096].fill(round as u8 ^ 0x5a);
            last = page * 4096;
        }
        let began = std::time::Instant::now();
        let list = host.new_list().unwrap();
        shadow.refresh(&list, start as u64, LEN as u64);
        if written {
            shadow.gpu_writes(&list, start as u64, WRITTEN as u64);
        }
        // SAFETY: an open list; live buffers of the sizes the passes reach
        // (`WRITTEN` bytes stored, `LEN` read, 64 KiB of the small one).
        unsafe {
            let l = &list.list;
            l.SetComputeRootSignature(&root);
            l.SetPipelineState(&pipeline);
            // Shaders write the declared part.
            if written {
                l.SetComputeRootShaderResourceView(0, small.GetGPUVirtualAddress());
                l.SetComputeRootUnorderedAccessView(1, shadow.buffer.GetGPUVirtualAddress());
                let constants = [256 * 64, 1, seed];
                l.SetComputeRoot32BitConstants(2, 3, constants.as_ptr().cast(), 0);
                l.Dispatch(256, (WRITTEN >> 20) as u32, 1);
                l.ResourceBarrier(&[transition(
                    &shadow.buffer,
                    D3D12_RESOURCE_STATE_UNORDERED_ACCESS,
                    D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE,
                )]);
            }
            // A pass reads all of it.
            l.SetComputeRootShaderResourceView(0, shadow.buffer.GetGPUVirtualAddress());
            l.SetComputeRootUnorderedAccessView(1, small.GetGPUVirtualAddress());
            let constants = [256 * 64, 0, seed];
            l.SetComputeRoot32BitConstants(2, 3, constants.as_ptr().cast(), 0);
            l.Dispatch(256, (LEN >> 20) as u32, 1);
            l.ResourceBarrier(&[
                transition(&shadow.buffer, D3D12_RESOURCE_STATE_NON_PIXEL_SHADER_RESOURCE, D3D12_RESOURCE_STATE_COMMON),
                transition(&small, D3D12_RESOURCE_STATE_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_COMMON),
            ]);
        }
        list.close();
        let recorded = std::time::Instant::now();
        // Prepared (the refresh, what goes up) and sent: it flies.
        host.execute_own(&list);
        let sent = std::time::Instant::now();
        // The card runs it, and what its shaders wrote is landed.
        settle_now(WHY_SYNC);
        let done = std::time::Instant::now();
        lists.push(list);
        if round + 1 == WARM {
            // (Counted from the first timed submission on.)
            SPLIT.iter().chain(&send::STATS).for_each(|n| n.store(0, Ordering::Relaxed));
        }
        if round >= WARM {
            recording.push((recorded - began).as_secs_f64() * 1e3);
            preparing.push((sent - recorded).as_secs_f64() * 1e3);
            settling.push((done - sent).as_secs_f64() * 1e3);
            // What shaders wrote: in title memory, or left on the card.
            let thread = (WRITTEN / 64 - 1) as u32;
            let wrote = stored(thread, seed).to_le_bytes();
            if written {
                landed += usize::from(title[WRITTEN - 64..WRITTEN - 60] == wrote);
                assert_eq!(look.at(&shadow.buffer, WRITTEN - 64)[..4], wrote, "the card holds what its shaders wrote");
            }
            // What the title wrote: on the card.
            sent_up += usize::from(look.at(&shadow.buffer, last) == [round as u8 ^ 0x5a; 16]);
        }
    }
    let median = |v: &mut Vec<f64>| {
        v.sort_by(f64::total_cmp);
        v[v.len() / 2]
    };
    let (r, p, s) = (median(&mut recording), median(&mut preparing), median(&mut settling));
    // The submitting thread's own account of its preparing ([`SPLIT`], as the
    // frame line has it), a submission in the mean, in microseconds.
    let split = |i: usize| SPLIT[i].load(Ordering::Relaxed) as f64 / 1e3 / ROUNDS as f64;
    let took = send::STATS.each_ref().map(|n| n.load(Ordering::Relaxed) as f64 / ROUNDS as f64);
    println!(
        "placement-result: {:>5.2} ms = recorded {r:.2} + prepared and sent {p:.2} + run and landed {s:.2}; shader writes in title memory \
         {landed}/{ROUNDS}, title writes on the card {sent_up}/{ROUNDS}; two sides: {}; made for memory read-only to the card: {}; in place: {}; tiles the CPU maps: {}\n\
         placement-split: of the preparing, us: asking the write watch {:.0}, refreshes {:.0}, snapshots {:.0}, for the card's side {:.0} \
         (taking {:.2} MiB in {:.0} runs out of the CPU's side {:.0}), sending the lists {:.0}",
        r + p + s,
        shadow.carded(),
        shadow.read_only_to_the_card(),
        shadow.in_place(),
        shadow.has_mapped_tiles(),
        split(0),
        split(6),
        split(3),
        split(4),
        took[0] / (1 << 20) as f64,
        took[1],
        took[3],
        split(5),
    );
    // In place, the title cannot change the memory's protection (the host's
    // rule, `crate::inplace`). What the runtime calls before the title's
    // call lets the buffer go, but what is let go is dropped
    // `VICTORY_BURY_LAG` submissions later (64): until then the title's call
    // is still refused. Said, not checked: with `VICTORY_BURY_LAG=0` in the
    // environment this run says "taken".
    if shadow.in_place() {
        use windows_sys::Win32::System::Memory::{PAGE_READONLY, PAGE_READWRITE, VirtualProtect};
        let protect = |how: u32| {
            let mut was = 0;
            // SAFETY: the test's own memory, all of it.
            unsafe { VirtualProtect(start as *const _, LEN, how, &mut was) != 0 }
        };
        let while_open = protect(PAGE_READONLY);
        if while_open {
            protect(PAGE_READWRITE);
        }
        drop(lists);
        drop(shadow);
        crate::inplace::title_memory_protecting(start, LEN);
        let let_go = protect(PAGE_READONLY);
        protect(PAGE_READWRITE);
        println!(
            "placement-protect: the title's change of protection while the memory is open in place: {}; after \
             `title_memory_protecting`: {}",
            if while_open { "taken" } else { "refused" },
            if let_go { "taken" } else { "refused" },
        );
    }
}

#[test]
#[ignore = "a measurement on the card: run it by name with --ignored --nocapture"]
fn placements() {
    if let Ok(which) = std::env::var(CHILD) {
        let (kind, pages) = which.split_once(',').expect("kind,pages");
        child(kind, pages.parse().expect("pages"));
        return;
    }
    eprintln!(
        "a title buffer of {} MiB: a pass reads it whole, shaders write {} MiB of it; medians of {ROUNDS} submissions",
        LEN >> 20,
        WRITTEN >> 20
    );
    for pages in PAGES {
        eprintln!("the title writes {pages} pages ({} MiB) before each submission:", (pages * 4096) >> 20);
        for (name, kind, settings) in PLACEMENTS {
            let mut cmd = std::process::Command::new(std::env::current_exe().unwrap());
            cmd.args(["host::placement::placements", "--exact", "--ignored", "--nocapture", "--test-threads=1"]);
            for (key, _) in std::env::vars_os().filter(|(k, _)| k.to_string_lossy().starts_with("VICTORY_")) {
                cmd.env_remove(key);
            }
            cmd.envs(BASE.iter().copied()).envs(settings.iter().copied()).env(CHILD, format!("{kind},{pages}"));
            let output = cmd.output().unwrap();
            let text = String::from_utf8_lossy(&output.stdout);
            let split = text.lines().find_map(|line| line.split_once("placement-split: ")).map_or("", |s| s.1);
            if let Some((_, protect)) = text.lines().find_map(|line| line.split_once("placement-protect: ")) {
                eprintln!("      {protect}");
            }
            match text.lines().find_map(|line| line.split_once("placement-result: ")) {
                Some((_, result)) => eprintln!("  {name:<58} {result}\n      {split}"),
                None => eprintln!("  {name}: no result ({})\n{}", output.status, String::from_utf8_lossy(&output.stderr)),
            }
        }
    }
}
