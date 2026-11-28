//! Standalone D3D12 shader-visible descriptor-heap probe.
//! Tests whether this GPU/driver can create a CBV_SRV_UAV shader-visible heap
//! of the vendored sizes, with and without the debug layer, and reports the
//! adapter, ResourceBindingTier, driver, and the exact HRESULT on failure.
//! It creates no window and runs no title.

use windows::core::Interface;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_2;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;

extern "system" {
    fn DXGIGetDebugInterface1(flags: u32, riid: *const windows::core::GUID, out: *mut *mut std::ffi::c_void) -> i32;
}

fn open_device(debug: bool) -> Option<ID3D12Device> {
    unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
        let adapter = factory.EnumAdapters1(0).ok()?;
        let desc = adapter.GetDesc1().ok()?;
        let name = String::from_utf16_lossy(&desc.Description).trim_end_matches('\0').to_string();
        println!("Adapter: {name}");
        println!("  VendorId=0x{:04x} DeviceId=0x{:04x} DedicatedVRAM={} MiB",
            desc.VendorId, desc.DeviceId, desc.DedicatedVideoMemory >> 20);
        if debug {
            let mut dbg: Option<ID3D12Debug> = None;
            let hr = DXGIGetDebugInterface1(0, &ID3D12Debug::IID, &mut dbg as *mut _ as *mut _);
            if hr == 0 {
                if let Some(d) = dbg { d.EnableDebugLayer(); println!("Debug layer: enabled"); }
            } else {
                println!("Debug layer: not available (hr=0x{hr:08x})");
            }
        }
        let mut device: Option<ID3D12Device> = None;
        let hr = D3D12CreateDevice(
            &adapter,
            D3D_FEATURE_LEVEL_12_2,
            &mut device as *mut _ as *mut _,
        );
        println!("D3D12CreateDevice -> {:?}", hr);
        let device = device?;

        let mut opts = D3D12_FEATURE_DATA_D3D12_OPTIONS::default();
        let hr = device.CheckFeatureSupport(
            D3D12_FEATURE_D3D12_OPTIONS,
            &mut opts as *mut _ as *mut _,
            std::mem::size_of_val(&opts) as u32,
        );
        if hr.is_ok() {
            println!("ResourceBindingTier: {:?}", opts.ResourceBindingTier);
            println!("ResourceHeapTier: {:?}", opts.ResourceHeapTier);
        }
        Some(device)
    }
}

fn try_heap(device: &ID3D12Device, n: u32, sampler: bool) -> i32 {
    let ty = if sampler { D3D12_DESCRIPTOR_HEAP_TYPE_SAMPLER } else { D3D12_DESCRIPTOR_HEAP_TYPE_CBV_SRV_UAV };
    let desc = D3D12_DESCRIPTOR_HEAP_DESC {
        Type: ty,
        NumDescriptors: n,
        Flags: D3D12_DESCRIPTOR_HEAP_FLAG_SHADER_VISIBLE,
        NodeMask: 0,
    };
    unsafe {
        match device.CreateDescriptorHeap::<ID3D12DescriptorHeap>(&desc) {
            Ok(_) => 0,
            Err(e) => e.code().0,
        }
    }
}

fn sweep(device: &ID3D12Device, debug: bool) {
    println!("\n=== shader-visible CBV_SRV_UAV heap sizes (0 = S_OK) [debug_layer={debug}] ===");
    let sizes: [u32; 8] = [1_000_000, 1_000_001, 1_048_576, 1_245_184, 2_097_152, 1_048_575, 999_999, 1_500_000];
    for n in sizes {
        let hr = try_heap(device, n, false);
        let ok = if hr == 0 { "OK".to_string() } else { format!("FAIL 0x{hr:08x}") };
        println!("  {n:>10} descriptors -> {ok}");
    }
    for n in [2048u32, 16384] {
        let hr = try_heap(device, n, true);
        println!("  sampler {n:>6} -> {}", if hr == 0 { "OK".to_string() } else { format!("FAIL 0x{hr:08x}") });
    }
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let debug = args.iter().any(|a| a == "--debug");
    println!("=== D3D12 shader-visible descriptor-heap probe ===\n");
    if let Some(device) = open_device(debug) {
        sweep(&device, debug);
    } else {
        println!("no device");
    }
}
