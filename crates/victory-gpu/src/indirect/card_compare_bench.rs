//! Direct Card Compare benchmark. Unlike replay, this compiles and executes
//! each shader variant in a fresh PSO, so captured DXIL cannot hide changes.

use crate::host::CARD_COMPARE;
use std::sync::atomic::{AtomicU64, Ordering};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D::Fxc::D3DCompile;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory2, DXGI_CREATE_FACTORY_FLAGS, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory4};
use windows::Win32::Graphics::Dxgi::Common::DXGI_SAMPLE_DESC;
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
use windows::core::{s, Interface};

const DISPATCHES: usize = 666;
const REPETITIONS_PER_VARIANT: usize = 100;
const PIECE: usize = 64 << 10;

#[test]
#[ignore = "RTX Card Compare benchmark; run explicitly with --ignored --nocapture"]
fn card_compare_100_repetitions() {
    let Some(host) = crate::host::host() else {
        eprintln!("card compare benchmark: no D3D12 host");
        return;
    };
    let device = &host.device;
    let (adapter, software) = adapter_name(device);
    assert!(!software, "Card Compare benchmark selected a software adapter: {adapter}");
    eprintln!("card compare benchmark adapter: {adapter}");

    let original_source = CARD_COMPARE.to_owned();
    let unrolled_source = CARD_COMPARE.replacen(
        "    [loop]\n    for (uint i = 1u; i < 64u; ++i)",
        "    [unroll]\n    for (uint i = 1u; i < 64u; ++i)",
        1,
    );
    let original = compile_pipeline(device, &original_source);
    let unrolled = compile_pipeline(device, &unrolled_source);
    eprintln!(
        "A original: {} bytes blake3={}; B unroll: {} bytes blake3={}; byte differences={}",
        original.dxil.len(),
        blake3::hash(&original.dxil).to_hex(),
        unrolled.dxil.len(),
        blake3::hash(&unrolled.dxil).to_hex(),
        original.dxil.iter().zip(&unrolled.dxil).filter(|(a, b)| a != b).count()
    );

    let dxc = compile_with_dxc(device, &unrolled_source);
    match &dxc {
        Some(dxc) => eprintln!(
            "C DXC SM6.x compiled: {} bytes blake3={}",
            dxc.dxil.len(),
            blake3::hash(&dxc.dxil).to_hex()
        ),
        None => eprintln!("C DXC SM6.x unavailable; cs_5_1 fallback retained"),
    }
    eprintln!(
        "D Wave32 not run: the ordered 64-part fold is semantically serial; a tree reduction would change hashes"
    );

    let queue: ID3D12CommandQueue = unsafe {
        device
            .CreateCommandQueue(&D3D12_COMMAND_QUEUE_DESC {
                Type: D3D12_COMMAND_LIST_TYPE_DIRECT,
                ..Default::default()
            })
            .unwrap()
    };
    let allocator = unsafe { device.CreateCommandAllocator(D3D12_COMMAND_LIST_TYPE_DIRECT).unwrap() };
    let list: ID3D12GraphicsCommandList = unsafe { device.CreateCommandList(0, D3D12_COMMAND_LIST_TYPE_DIRECT, &allocator, None).unwrap() };
    unsafe { list.Close().unwrap() };
    let fence = unsafe { device.CreateFence(0, D3D12_FENCE_FLAG_NONE).unwrap() };
    let event = unsafe { CreateEventW(None, false, false, None).unwrap() };
    let frequency = unsafe { queue.GetTimestampFrequency().unwrap().max(1) as f64 };
    let stamps = timestamp_heap(device);
    let stamp_back = buffer(device, 16, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST).0;
    let submitted = AtomicU64::new(0);

    for (case_index, &(size, mutation)) in [(64 << 10, "unchanged"), (256 << 10, "partial"), (1 << 20, "total")].iter().enumerate() {
        let skew = (case_index as u32) * 16;
        let source_size = size + PIECE;
        let (source, source_ptr) = buffer(device, source_size as u64, D3D12_HEAP_TYPE_UPLOAD, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_GENERIC_READ);
        let source_gpu = unsafe { source.GetGPUVirtualAddress() };
        let pieces = size / PIECE;
        let (hashes, _) = buffer(device, (pieces * 16).max(64) as u64, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        let (differs, _) = buffer(device, (DISPATCHES * 4) as u64, D3D12_HEAP_TYPE_DEFAULT, D3D12_RESOURCE_FLAG_ALLOW_UNORDERED_ACCESS, D3D12_RESOURCE_STATE_UNORDERED_ACCESS);
        let hashes_gpu = unsafe { hashes.GetGPUVirtualAddress() };
        let differs_gpu = unsafe { differs.GetGPUVirtualAddress() };
        let (hash_back, _) = buffer(device, (pieces * 16).max(64) as u64, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
        let (diff_back, _) = buffer(device, (DISPATCHES * 4) as u64, D3D12_HEAP_TYPE_READBACK, D3D12_RESOURCE_FLAG_NONE, D3D12_RESOURCE_STATE_COPY_DEST);
        let base = pattern(source_size);
        write_case(source_ptr, &base, "unchanged");
        for piece in 0..pieces {
            run_card_compare(device, &queue, &allocator, &list, &fence, event, &stamps, &stamp_back, &source, source_gpu, &hashes, hashes_gpu, &differs, differs_gpu, &original, size, pieces, skew, piece, 0, frequency, &submitted);
        }
        let hash_a = readback(device, &queue, &allocator, &list, &fence, event, &hashes, &hash_back, pieces * 16, &submitted);
        write_case(source_ptr, &base, "unchanged");
        for piece in 0..pieces {
            run_card_compare(device, &queue, &allocator, &list, &fence, event, &stamps, &stamp_back, &source, source_gpu, &hashes, hashes_gpu, &differs, differs_gpu, &unrolled, size, pieces, skew, piece, 0, frequency, &submitted);
        }
        let hash_b = readback(device, &queue, &allocator, &list, &fence, event, &hashes, &hash_back, pieces * 16, &submitted);
        assert_eq!(hash_a, hash_b, "A/B hashes differ for size={size} skew={skew}");

        let mut variants = vec![("A original", &original), ("B unroll", &unrolled)];
        if let Some(dxc) = dxc.as_ref() {
            variants.push(("C DXC", dxc));
        }
        for (_, variant) in &variants {
            for warmup in 0..5 {
                write_case(source_ptr, &base, mutation);
                let _ = run_card_compare(device, &queue, &allocator, &list, &fence, event, &stamps, &stamp_back, &source, source_gpu, &hashes, hashes_gpu, &differs, differs_gpu, variant, size, pieces, skew, warmup % pieces, 1, frequency, &submitted);
            }
        }
        for (label, variant) in &variants {
            write_case(source_ptr, &base, "unchanged");
            let _ = run_card_compare(device, &queue, &allocator, &list, &fence, event, &stamps, &stamp_back, &source, source_gpu, &hashes, hashes_gpu, &differs, differs_gpu, variant, size, pieces, skew, 0, 0, frequency, &submitted);
            let hash = readback(device, &queue, &allocator, &list, &fence, event, &hashes, &hash_back, pieces * 16, &submitted);
            assert_eq!(hash, hash_a, "{label} hash differs from A for size={size} skew={skew}");
        }
        let mut expected_mutated_hash = None;
        for (label, variant) in &variants {
            write_case(source_ptr, &base, mutation);
            let _ = run_card_compare(device, &queue, &allocator, &list, &fence, event, &stamps, &stamp_back, &source, source_gpu, &hashes, hashes_gpu, &differs, differs_gpu, variant, size, pieces, skew, 0, 1, frequency, &submitted);
            let hash = readback(device, &queue, &allocator, &list, &fence, event, &hashes, &hash_back, pieces * 16, &submitted);
            if let Some(expected) = &expected_mutated_hash {
                assert_eq!(hash, *expected, "{label} mutated hash differs from A for size={size} skew={skew}");
            } else {
                expected_mutated_hash = Some(hash);
            }
        }
        let mut times: Vec<Vec<f64>> = variants
            .iter()
            .map(|_| Vec::with_capacity(REPETITIONS_PER_VARIANT))
            .collect();
        for repetition in 0..(REPETITIONS_PER_VARIANT * variants.len()) {
            let variant_index = repetition % variants.len();
            write_case(source_ptr, &base, mutation);
            let elapsed = run_card_compare(device, &queue, &allocator, &list, &fence, event, &stamps, &stamp_back, &source, source_gpu, &hashes, hashes_gpu, &differs, differs_gpu, variants[variant_index].1, size, pieces, skew, repetition % pieces, 1, frequency, &submitted);
            times[variant_index].push(elapsed);
        }
        let flags = readback(device, &queue, &allocator, &list, &fence, event, &differs, &diff_back, DISPATCHES * 4, &submitted);
        let flagged = flags.chunks_exact(4).filter(|word| u32::from_le_bytes((*word).try_into().unwrap()) & 1 != 0).count();
        eprintln!("case={mutation} size={size} skew={skew} flagged_dispatches={flagged}/{DISPATCHES}");
        for ((label, _), values) in variants.iter().zip(&mut times) {
            values.sort_by(f64::total_cmp);
            let median = values[values.len() / 2];
            let p95 = values[(values.len() * 95 / 100).min(values.len() - 1)];
            let p99 = values[(values.len() * 99 / 100).min(values.len() - 1)];
            let bandwidth = (DISPATCHES * PIECE) as f64 / (median / 1e3) / (1u64 << 30) as f64;
            eprintln!("  {label}: median={median:.4} ms p95={p95:.4} ms p99={p99:.4} ms bandwidth={bandwidth:.2} GiB/s");
        }
    }
}

struct CardComparePipeline {
    root: ID3D12RootSignature,
    pso: ID3D12PipelineState,
    dxil: Vec<u8>,
}

fn adapter_name(device: &ID3D12Device) -> (String, bool) {
    unsafe {
        let factory = CreateDXGIFactory2::<IDXGIFactory4>(DXGI_CREATE_FACTORY_FLAGS(0)).unwrap();
        let adapter = factory.EnumAdapterByLuid::<windows::Win32::Graphics::Dxgi::IDXGIAdapter1>(device.GetAdapterLuid()).unwrap();
        let desc = adapter.GetDesc1().unwrap();
        (String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_owned(), desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0)
    }
}

fn compile_pipeline(device: &ID3D12Device, source: &str) -> CardComparePipeline {
    let mut code = None;
    unsafe {
        D3DCompile(source.as_ptr().cast(), source.len(), s!("card_compare"), None, None, s!("main"), s!("cs_5_1"), 0, 0, &mut code, None).unwrap();
        let code = code.unwrap();
        pipeline_from_dxil(device, std::slice::from_raw_parts(code.GetBufferPointer().cast(), code.GetBufferSize()).to_vec())
    }
}

fn compile_with_dxc(device: &ID3D12Device, source: &str) -> Option<CardComparePipeline> {
    let dxc = std::env::var_os("VICTORY_DXC")
        .or_else(|| std::env::var_os("DXC"))
        .or_else(|| Some("dxc.exe".into()))?;
    let dir = tempfile::tempdir().ok()?;
    let input = dir.path().join("card_compare.hlsl");
    let output = dir.path().join("card_compare.dxil");
    std::fs::write(&input, source).ok()?;
    let status = std::process::Command::new(&dxc).args(["-T", "cs_6_0", "-E", "main", "-O3", "-Fo"]).arg(&output).arg(&input).status().ok()?;
    if !status.success() {
        return None;
    }
    if let Some(validator) = std::env::var_os("VICTORY_DXIL_VALIDATOR")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::path::Path::new(&dxc)
                .parent()
                .map(|path| path.join("dxv.exe"))
        })
        .filter(|path| path.is_file())
    {
        if !std::process::Command::new(validator)
            .arg(&output)
            .status()
            .ok()?
            .success()
        {
            return None;
        }
    }
    Some(pipeline_from_dxil(device, std::fs::read(output).ok()?))
}

fn pipeline_from_dxil(device: &ID3D12Device, dxil: Vec<u8>) -> CardComparePipeline {
    unsafe {
        let root = device.CreateRootSignature(0, &dxil).unwrap();
        let pso = device.CreateComputePipelineState(&D3D12_COMPUTE_PIPELINE_STATE_DESC { pRootSignature: std::mem::transmute_copy(&root), CS: D3D12_SHADER_BYTECODE { pShaderBytecode: dxil.as_ptr().cast(), BytecodeLength: dxil.len() }, ..Default::default() }).unwrap();
        CardComparePipeline { root, pso, dxil }
    }
}

fn pattern(size: usize) -> Vec<u8> {
    (0..size).map(|i| (i as u32).wrapping_mul(2_654_435_761).rotate_left(7) as u8).collect()
}

fn write_case(ptr: *mut u8, base: &[u8], case: &str) {
    unsafe { std::ptr::copy_nonoverlapping(base.as_ptr(), ptr, base.len()); }
    match case {
        "partial" => unsafe { std::slice::from_raw_parts_mut(ptr.add(12_288), 8_192).fill(0xA5) },
        "total" => unsafe { std::slice::from_raw_parts_mut(ptr, base.len()).fill(0x5A) },
        _ => {}
    }
}

fn timestamp_heap(device: &ID3D12Device) -> ID3D12QueryHeap {
    unsafe {
        let mut heap = None;
        device.CreateQueryHeap(&D3D12_QUERY_HEAP_DESC { Type: D3D12_QUERY_HEAP_TYPE_TIMESTAMP, Count: 2, NodeMask: 0 }, &mut heap).unwrap();
        heap.unwrap()
    }
}

fn buffer(device: &ID3D12Device, size: u64, heap: D3D12_HEAP_TYPE, flags: D3D12_RESOURCE_FLAGS, state: D3D12_RESOURCE_STATES) -> (ID3D12Resource, *mut u8) {
    unsafe {
        let mut resource: Option<ID3D12Resource> = None;
        device.CreateCommittedResource(&D3D12_HEAP_PROPERTIES { Type: heap, ..Default::default() }, D3D12_HEAP_FLAG_NONE, &D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: size.max(65536), Height: 1, DepthOrArraySize: 1, MipLevels: 1, SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 }, Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags: flags, ..Default::default() }, state, None, &mut resource).unwrap();
        let resource = resource.unwrap();
        let mut ptr = std::ptr::null_mut();
        if heap == D3D12_HEAP_TYPE_UPLOAD { resource.Map(0, None, Some(&mut ptr)).unwrap(); }
        (resource, ptr.cast())
    }
}

fn uav_barrier() -> D3D12_RESOURCE_BARRIER {
    D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_UAV, Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE, Anonymous: D3D12_RESOURCE_BARRIER_0 { UAV: std::mem::ManuallyDrop::new(D3D12_RESOURCE_UAV_BARRIER { pResource: std::mem::ManuallyDrop::new(None) }) } }
}

fn run_card_compare(_device: &ID3D12Device, queue: &ID3D12CommandQueue, allocator: &ID3D12CommandAllocator, list: &ID3D12GraphicsCommandList, fence: &ID3D12Fence, event: HANDLE, stamps: &ID3D12QueryHeap, stamp_back: &ID3D12Resource, _source: &ID3D12Resource, source_gpu: u64, _hashes: &ID3D12Resource, hash_gpu: u64, _differs: &ID3D12Resource, differ_gpu: u64, pipeline: &CardComparePipeline, size: usize, pieces: usize, skew: u32, first_piece: usize, mode: u32, frequency: f64, submitted: &AtomicU64) -> f64 {
    let signal = submitted.fetch_add(1, Ordering::Relaxed) + 1;
    unsafe {
        allocator.Reset().unwrap();
        list.Reset(allocator, None).unwrap();
        list.EndQuery(stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0);
        list.SetComputeRootSignature(&pipeline.root);
        list.SetPipelineState(&pipeline.pso);
        list.SetComputeRootShaderResourceView(1, source_gpu);
        list.SetComputeRootUnorderedAccessView(2, hash_gpu);
        list.SetComputeRootUnorderedAccessView(3, differ_gpu);
        for i in 0..DISPATCHES {
            let constants = [((first_piece + i) % pieces) as u32, skew, size as u32, 1, (i * 4) as u32, mode];
            list.SetComputeRoot32BitConstants(0, 6, constants.as_ptr().cast(), 0);
            list.Dispatch(1, 1, 1);
            list.ResourceBarrier(&[uav_barrier()]);
        }
        list.EndQuery(stamps, D3D12_QUERY_TYPE_TIMESTAMP, 1);
        list.ResolveQueryData(stamps, D3D12_QUERY_TYPE_TIMESTAMP, 0, 2, stamp_back, 0);
        list.Close().unwrap();
        queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
        queue.Signal(fence, signal).unwrap();
        fence.SetEventOnCompletion(signal, event).unwrap();
        WaitForSingleObject(event, INFINITE);
        let mut ptr = std::ptr::null_mut();
        stamp_back.Map(0, None, Some(&mut ptr)).unwrap();
        let ticks = std::slice::from_raw_parts(ptr.cast::<u64>(), 2)[1].saturating_sub(std::slice::from_raw_parts(ptr.cast::<u64>(), 2)[0]);
        stamp_back.Unmap(0, None);
        ticks as f64 / frequency * 1e3
    }
}

fn readback(_device: &ID3D12Device, queue: &ID3D12CommandQueue, allocator: &ID3D12CommandAllocator, list: &ID3D12GraphicsCommandList, fence: &ID3D12Fence, event: HANDLE, source: &ID3D12Resource, destination: &ID3D12Resource, size: usize, submitted: &AtomicU64) -> Vec<u8> {
    let signal = submitted.fetch_add(1, Ordering::Relaxed) + 1;
    unsafe {
        allocator.Reset().unwrap();
        list.Reset(allocator, None).unwrap();
        list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE, Anonymous: D3D12_RESOURCE_BARRIER_0 { Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER { pResource: std::mem::ManuallyDrop::new(Some(source.clone())), Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, StateBefore: D3D12_RESOURCE_STATE_UNORDERED_ACCESS, StateAfter: D3D12_RESOURCE_STATE_COPY_SOURCE }) } }]);
        list.CopyBufferRegion(destination, 0, source, 0, size as u64);
        list.ResourceBarrier(&[D3D12_RESOURCE_BARRIER { Type: D3D12_RESOURCE_BARRIER_TYPE_TRANSITION, Flags: D3D12_RESOURCE_BARRIER_FLAG_NONE, Anonymous: D3D12_RESOURCE_BARRIER_0 { Transition: std::mem::ManuallyDrop::new(D3D12_RESOURCE_TRANSITION_BARRIER { pResource: std::mem::ManuallyDrop::new(Some(source.clone())), Subresource: D3D12_RESOURCE_BARRIER_ALL_SUBRESOURCES, StateBefore: D3D12_RESOURCE_STATE_COPY_SOURCE, StateAfter: D3D12_RESOURCE_STATE_UNORDERED_ACCESS }) } }]);
        list.Close().unwrap();
        queue.ExecuteCommandLists(&[Some(list.cast().unwrap())]);
        queue.Signal(fence, signal).unwrap();
        fence.SetEventOnCompletion(signal, event).unwrap();
        WaitForSingleObject(event, INFINITE);
        let mut ptr = std::ptr::null_mut();
        destination.Map(0, None, Some(&mut ptr)).unwrap();
        let output = std::slice::from_raw_parts(ptr.cast::<u8>(), size).to_vec();
        destination.Unmap(0, None);
        output
    }
}
