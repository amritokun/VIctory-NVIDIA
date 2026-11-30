//! What the card's allocations add to the process's write-combined private
//! memory: buffers, a heap and a texture in the card's own memory, an upload
//! buffer, a write-back L0 buffer and a GPU_UPLOAD buffer are made one by one,
//! and after each the process's private bytes and its write-combined private
//! regions (committed, and in physical memory) are said.
//!
//!     cargo run --release -p victory-gpu --example wc_probe
//!
//! Found with it (2026-11-29, RTX 4060 8 GB, Resizable BAR on, BAR1 8 GiB):
//! every `DEFAULT` allocation adds its whole size to the private bytes and to
//! the write-combined regions, and nothing in memory (the driver maps the
//! card's memory for the CPU); an upload buffer adds its size to both and is
//! in memory at once; a write-back L0 buffer is private but not
//! write-combined; a GPU_UPLOAD buffer the CPU wrote is write-combined and in
//! the working set.
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_0;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;

fn private_bytes() -> u64 {
    use windows_sys::Win32::System::ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS};
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let mut c = PROCESS_MEMORY_COUNTERS { cb: size_of::<PROCESS_MEMORY_COUNTERS>() as u32, ..Default::default() };
    // SAFETY: our own process and a sized structure.
    unsafe { K32GetProcessMemoryInfo(GetCurrentProcess(), &mut c, c.cb) };
    c.PagefileUsage as u64
}

/// Write-combined private bytes: committed, in memory, regions.
fn write_combined() -> (u64, u64, usize) {
    use windows_sys::Win32::System::Memory::{MEM_COMMIT, MEM_PRIVATE, MEMORY_BASIC_INFORMATION, PAGE_WRITECOMBINE, VirtualQuery};
    use windows_sys::Win32::System::ProcessStatus::K32QueryWorkingSetEx;
    use windows_sys::Win32::System::Threading::GetCurrentProcess;
    let (mut committed, mut present, mut regions) = (0, 0, 0);
    let mut at = 0usize;
    loop {
        // SAFETY: plain data the query fills in.
        let mut info: MEMORY_BASIC_INFORMATION = unsafe { std::mem::zeroed() };
        // SAFETY: a query of our own address space.
        if unsafe { VirtualQuery(at as *const _, &mut info, size_of::<MEMORY_BASIC_INFORMATION>()) } == 0 {
            break;
        }
        at = info.BaseAddress as usize + info.RegionSize;
        if info.State != MEM_COMMIT || info.Type != MEM_PRIVATE || info.Protect & PAGE_WRITECOMBINE == 0 {
            continue;
        }
        committed += info.RegionSize as u64;
        regions += 1;
        let base = info.BaseAddress as usize;
        let mut asked: Vec<[usize; 2]> = (0..info.RegionSize).step_by(16 << 12).map(|o| [base + o, 0]).collect();
        // SAFETY: entries of two words, as the call fills them.
        if unsafe { K32QueryWorkingSetEx(GetCurrentProcess(), asked.as_mut_ptr().cast(), (asked.len() * 16) as u32) } != 0 {
            present += asked.iter().filter(|a| a[1] & 1 != 0).count() as u64 * (16 << 12);
        }
    }
    (committed, present, regions)
}

fn say(step: &str) {
    let (wc, wc_in, n) = write_combined();
    println!(
        "{step:48} private {:6} MB; write-combined {:6} MB committed ({:5} MB in memory, {n} regions)",
        private_bytes() >> 20,
        wc >> 20,
        wc_in >> 20
    );
}

fn main() -> windows::core::Result<()> {
    // SAFETY: plain D3D12 calls with valid out pointers; mappings are written
    // within their size.
    unsafe {
        let mut device: Option<ID3D12Device> = None;
        D3D12CreateDevice(None, D3D_FEATURE_LEVEL_12_0, &mut device)?;
        let device = device.unwrap();
        say("device");
        let buffer = |props: D3D12_HEAP_PROPERTIES, size: u64, state| -> windows::core::Result<ID3D12Resource> {
            let mut r: Option<ID3D12Resource> = None;
            let desc = D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
                Width: size,
                Height: 1,
                DepthOrArraySize: 1,
                MipLevels: 1,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
                ..Default::default()
            };
            device.CreateCommittedResource(&props, D3D12_HEAP_FLAG_NONE, &desc, state, None, &mut r)?;
            Ok(r.unwrap())
        };
        let write = |r: &ID3D12Resource, size: usize| -> windows::core::Result<()> {
            let mut p = std::ptr::null_mut();
            r.Map(0, None, Some(&mut p))?;
            std::ptr::write_bytes(p.cast::<u8>(), 1, size);
            Ok(())
        };
        let kind = |t| D3D12_HEAP_PROPERTIES { Type: t, ..Default::default() };
        let mut card = vec![];
        for _ in 0..4 {
            card.push(buffer(kind(D3D12_HEAP_TYPE_DEFAULT), 256 << 20, D3D12_RESOURCE_STATE_COMMON)?);
        }
        say("+4 x 256 MiB DEFAULT buffers");
        let mut heap: Option<ID3D12Heap> = None;
        device.CreateHeap(
            &D3D12_HEAP_DESC {
                SizeInBytes: 512 << 20,
                Properties: kind(D3D12_HEAP_TYPE_DEFAULT),
                Alignment: 0,
                Flags: D3D12_HEAP_FLAG_ALLOW_ALL_BUFFERS_AND_TEXTURES,
            },
            &mut heap,
        )?;
        say("+512 MiB DEFAULT heap");
        let mut texture: Option<ID3D12Resource> = None;
        device.CreateCommittedResource(
            &kind(D3D12_HEAP_TYPE_DEFAULT),
            D3D12_HEAP_FLAG_NONE,
            &D3D12_RESOURCE_DESC {
                Dimension: D3D12_RESOURCE_DIMENSION_TEXTURE2D,
                Width: 8192,
                Height: 8192,
                DepthOrArraySize: 1,
                MipLevels: 1,
                Format: DXGI_FORMAT_R8G8B8A8_UNORM,
                SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
                ..Default::default()
            },
            D3D12_RESOURCE_STATE_COMMON,
            None,
            &mut texture,
        )?;
        say("+256 MiB DEFAULT texture");
        let upload = buffer(kind(D3D12_HEAP_TYPE_UPLOAD), 256 << 20, D3D12_RESOURCE_STATE_GENERIC_READ)?;
        say("+256 MiB UPLOAD buffer, not mapped");
        write(&upload, 256 << 20)?;
        say("  mapped and written");
        let l0 = D3D12_HEAP_PROPERTIES {
            Type: D3D12_HEAP_TYPE_CUSTOM,
            CPUPageProperty: D3D12_CPU_PAGE_PROPERTY_WRITE_BACK,
            MemoryPoolPreference: D3D12_MEMORY_POOL_L0,
            ..Default::default()
        };
        let wb = buffer(l0, 256 << 20, D3D12_RESOURCE_STATE_COMMON)?;
        write(&wb, 256 << 20)?;
        say("+256 MiB CUSTOM L0 WRITE_BACK, written");
        match buffer(kind(D3D12_HEAP_TYPE_GPU_UPLOAD), 256 << 20, D3D12_RESOURCE_STATE_COMMON) {
            Ok(bar) => {
                write(&bar, 256 << 20)?;
                say("+256 MiB GPU_UPLOAD, written");
                card.push(bar);
            }
            Err(e) => println!("GPU_UPLOAD refused: {e}"),
        }
        drop(card);
        say("DEFAULT buffers and GPU_UPLOAD gone");
        drop((heap, texture, upload, wb));
        say("all gone");
    }
    Ok(())
}
