//! D3D12 zero-copy probe: GPU_UPLOAD support, D3D12_FEATURE_EXISTING_HEAPS,
//! OpenExistingHeapFromAddress/FromFileMapping, CreatePlacedResource on them.
//! Standalone: no window, no title. Reports exact HRESULTs for THIS machine.
use windows::core::Interface;
use windows::Win32::Graphics::Dxgi::Common::{DXGI_FORMAT_UNKNOWN, DXGI_SAMPLE_DESC, DXGI_FORMAT};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Graphics::Direct3D::D3D_FEATURE_LEVEL_12_2;
use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::*;
use windows::Win32::System::Memory::{VirtualAlloc, MEM_COMMIT, MEM_RESERVE, PAGE_READWRITE, PAGE_EXECUTE_READWRITE, PAGE_WRITECOMBINE};

unsafe fn open_device() -> Option<ID3D12Device> {
    let factory: IDXGIFactory4 = CreateDXGIFactory2(DXGI_CREATE_FACTORY_FLAGS(0)).ok()?;
    let adapter = factory.EnumAdapters1(0).ok()?;
    let d = adapter.GetDesc1().ok()?;
    println!("Adapter: {}", String::from_utf16_lossy(&d.Description).trim_end_matches('\0'));
    println!("  VRAM={} MiB  ReBAR? (check below)", d.DedicatedVideoMemory >> 20);
    let mut dev: Option<ID3D12Device> = None;
    let hr = D3D12CreateDevice(&adapter, D3D_FEATURE_LEVEL_12_2, &mut dev as *mut _ as *mut _);
    println!("D3D12CreateDevice -> {:?}", hr);
    dev
}

unsafe fn opt16(dev: &ID3D12Device) -> bool {
    let mut o = D3D12_FEATURE_DATA_D3D12_OPTIONS16::default();
    let ok = dev.CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS16, &mut o as *mut _ as *mut _, std::mem::size_of_val(&o) as u32).is_ok();
    let sup = ok && o.GPUUploadHeapSupported.as_bool();
    println!("OPTIONS16.GPUUploadHeapSupported = {sup}  (ok={ok})");
    sup
}

unsafe fn existing_heaps(dev: &ID3D12Device) {
    let mut d = D3D12_FEATURE_DATA_EXISTING_HEAPS::default();
    let hr = dev.CheckFeatureSupport(D3D12_FEATURE_EXISTING_HEAPS, &mut d as *mut _ as *mut _, std::mem::size_of_val(&d) as u32);
    println!("FEATURE_EXISTING_HEAPS -> {:?} Supported={}", hr, d.Supported.as_bool());
}

unsafe fn gpu_upload_commit(dev: &ID3D12Device) {
    let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_GPU_UPLOAD, ..Default::default() };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
        Width: 1 << 20,
        Height: 1, DepthOrArraySize: 1, MipLevels: 1,
        Format: DXGI_FORMAT_UNKNOWN,
        SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Alignment: 0,
        Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
        Flags: D3D12_RESOURCE_FLAG_NONE,
    };
    let mut res: Option<ID3D12Resource> = None;
    let hr = dev.CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut res as *mut _ as *mut _);
    println!("CreateCommittedResource(GPU_UPLOAD 1MB) -> {:?}", hr);
    if let Some(r) = res {
        let mut p = std::ptr::null_mut();
        let m = r.Map(0, None, Some(&mut p));
        println!("  Map(GPU_UPLOAD) -> {:?}  ptr_null={}", m, p.is_null());
        if !p.is_null() { std::ptr::write_bytes(p as *mut u8, 0xAB, 4096); r.Unmap(0, None); println!("  wrote 4KiB to mapped GPU_UPLOAD OK"); }
    }
}

unsafe fn open_heap_from_addr(dev: &ID3D12Device) {
    // A page-aligned private allocation the CPU owns (stands in for guest RAM).
    let p = VirtualAlloc(None, 1 << 20, MEM_COMMIT | MEM_RESERVE, PAGE_READWRITE);
    if p.is_null() { println!("VirtualAlloc failed"); return; }
    let dev3: Result<ID3D12Device3, _> = dev.cast();
    let Ok(d3) = dev3 else { println!("no ID3D12Device3"); return; };
    let heap: Result<ID3D12Heap, _> = d3.OpenExistingHeapFromAddress(p);
    println!("OpenExistingHeapFromAddress(1MB VirtualAlloc) -> {:?}", heap.as_ref().map(|_| "OK").map_err(|e| e.code().0));
    if let Ok(h) = heap {
        // Place a buffer on it and try to map the SAME address the CPU owns.
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 1 << 20,
            Height: 1, DepthOrArraySize: 1, MipLevels: 1, Format: DXGI_FORMAT_UNKNOWN,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
        Alignment: 0,
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags: D3D12_RESOURCE_FLAG_NONE,
        };
        let mut res: Option<ID3D12Resource> = None;
        let hr = dev.CreatePlacedResource(&h, 0, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut res as *mut _ as *mut _);
        println!("  CreatePlacedResource on existing heap -> {:?}", hr);
    }
    let _ = PAGE_EXECUTE_READWRITE; let _ = HANDLE::default();
}


unsafe fn open_heap_variants(dev: &ID3D12Device) {
    let dev3: Result<ID3D12Device3, _> = dev.cast();
    let d3 = match dev3 { Ok(d)=>d, Err(_)=>{println!("no Device3");return;} };
    let desc = D3D12_RESOURCE_DESC {
        Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width: 1<<20,
        Height:1,DepthOrArraySize:1,MipLevels:1,Format:DXGI_FORMAT_UNKNOWN,
        SampleDesc:DXGI_SAMPLE_DESC{Count:1,Quality:0},Alignment:0,
        Layout:D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags:D3D12_RESOURCE_FLAG_NONE,
    };
    // (1) PAGE_READWRITE alloc + OpenExistingHeapFromAddress1(ptr,size)
    for (label,prot) in [("READWRITE",PAGE_READWRITE),("WRITECOMBINE",PAGE_WRITECOMBINE)] {
        let p = VirtualAlloc(None, 1<<20, MEM_COMMIT|MEM_RESERVE, prot);
        if p.is_null(){println!("[{label}] alloc fail");continue;}
        let h1: Result<ID3D12Heap,_> = d3.OpenExistingHeapFromAddress(p);
        println!("[{label}] OpenExistingHeapFromAddress -> {:?}", h1.as_ref().map(|_|"OK").map_err(|e|e.code().0));
        let d13: Result<ID3D12Device13,_> = dev.cast(); let h1b: Result<ID3D12Heap,_> = match d13 { Ok(d)=> d.OpenExistingHeapFromAddress1(p, 1<<20), Err(_)=> Err(windows::core::Error::from_hresult(windows::core::HRESULT(0x80004002u32 as i32))) };
        println!("[{label}] OpenExistingHeapFromAddress1(ptr,size) -> {:?}", h1b.as_ref().map(|_|"OK").map_err(|e|e.code().0));
        for (tag,h) in [("addr",h1),("addr1",h1b)] {
            if let Ok(hh)=h {
                let mut res:Option<ID3D12Resource>=None;
                let hr=dev.CreatePlacedResource(&hh,0,&desc,D3D12_RESOURCE_STATE_COMMON,None,&mut res as *mut _ as *mut _);
                println!("   [{label}/{tag}] CreatePlacedResource -> {:?}", hr.map(|_|0).map_err(|e|e.code().0));
            }
        }
    }
}


unsafe fn file_mapping_heap(dev: &ID3D12Device) {
    use windows::Win32::System::Memory::{CreateFileMappingW, MapViewOfFile, FILE_MAP_ALL_ACCESS, MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READWRITE as P_RW, FILE_MAP_WRITE};
    use windows::Win32::Foundation::{INVALID_HANDLE_VALUE};
    let size = (1usize)<<20;
    let hmap = CreateFileMappingW(INVALID_HANDLE_VALUE, None, P_RW, (size>>32) as u32, (size & 0xffffffff) as u32, windows::core::PCWSTR::null());
    let Ok(hmap)=hmap else { println!("[filemap] CreateFileMappingW fail: {:?}", hmap.err()); return; };
    let view = MapViewOfFile(hmap, FILE_MAP_ALL_ACCESS, 0,0, size);
    println!("[filemap] mapping+view -> view_null={}", view.Value.is_null());
    let dev3: Result<ID3D12Device3,_> = dev.cast();
    let Ok(d3)=dev3 else {println!("no dev3");return;};
    let heap: Result<ID3D12Heap,_> = d3.OpenExistingHeapFromFileMapping(hmap);
    println!("[filemap] OpenExistingHeapFromFileMapping -> {:?}", heap.as_ref().map(|_|"OK").map_err(|e|e.code().0));
    if let Ok(hh)=heap {
        let desc = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width:size as u64,
            Height:1,DepthOrArraySize:1,MipLevels:1,Format:DXGI_FORMAT_UNKNOWN,
            SampleDesc:DXGI_SAMPLE_DESC{Count:1,Quality:0},Alignment:0,
            Layout:D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags:D3D12_RESOURCE_FLAG_NONE };
        let mut res:Option<ID3D12Resource>=None;
        let hr=dev.CreatePlacedResource(&hh,0,&desc,D3D12_RESOURCE_STATE_COMMON,None,&mut res as *mut _ as *mut _);
        println!("[filemap] CreatePlacedResource -> {:?}", hr.map(|_|0).map_err(|e|e.code().0));
    }
    let _=MEMORY_MAPPED_VIEW_ADDRESS::default(); let _=FILE_MAP_WRITE;
}


unsafe fn pocb_record(dev: &ID3D12Device) {
    // PoC B封存记录: heap flags / ALLOW_CROSS_ADAPTER / debug layer 能否给出原因.
    use windows::Win32::Graphics::Direct3D12::D3D12_HEAP_FLAG_SHARED;
    // Debug layer on (needs DXGIGetDebugInterface1) - report availability + try enabling.
    #[link(name="dxgi")] extern "system" { fn DXGIGetDebugInterface1(flags:u32, riid:*const windows::core::GUID, out:*mut *mut std::ffi::c_void)->i32; }
    let mut dbg: Option<ID3D12Debug> = None;
    let hr = DXGIGetDebugInterface1(0, &ID3D12Debug::IID, &mut dbg as *mut _ as *mut _);
    if hr==0 { if let Some(d)=&dbg { d.EnableDebugLayer(); println!("[pocb] debug layer: available+enabled"); } } else { println!("[pocb] debug layer: NOT available hr=0x{hr:08x}"); }
    let dev3: Result<ID3D12Device3,_> = dev.cast();
    let Ok(d3)=dev3 else {println!("no dev3");return;};
    let p = VirtualAlloc(None, 1<<20, MEM_COMMIT|MEM_RESERVE, PAGE_READWRITE);
    let h: Result<ID3D12Heap,_> = d3.OpenExistingHeapFromAddress(p);
    let Ok(hh)=h else {println!("[pocb] heap open fail");return;};
    // GetDesc on the heap to see its flags/type.
    let hd = hh.GetDesc();
    println!("[pocb] heap desc: Type={:?} Flags=0x{:x} Size={}", hd.Properties.Type, hd.Flags.0, hd.SizeInBytes);
    // Try placed buffer with D3D12_HEAP_FLAG_NONE on it; also report debug-layer message.
    for (tag,flags) in [("NONE", D3D12_RESOURCE_FLAG_NONE)] {
        let desc = D3D12_RESOURCE_DESC { Dimension: D3D12_RESOURCE_DIMENSION_BUFFER, Width:1<<20,
            Height:1,DepthOrArraySize:1,MipLevels:1,Format:DXGI_FORMAT_UNKNOWN,
            SampleDesc:DXGI_SAMPLE_DESC{Count:1,Quality:0},Alignment:0,
            Layout:D3D12_TEXTURE_LAYOUT_ROW_MAJOR, Flags:flags };
        let mut res:Option<ID3D12Resource>=None;
        let r=dev.CreatePlacedResource(&hh,0,&desc,D3D12_RESOURCE_STATE_COMMON,None,&mut res as *mut _ as *mut _);
        println!("[pocb/{tag}] CreatePlacedResource flags={:?} -> {:?}", flags, r.map(|_|0).map_err(|e|(e.code().0, e.message().to_string())));
    }
    // ALLOW_CROSS_ADAPTER heap: not shared heap; just note the constant exists (needs cross-adapter device).
    println!("[pocb] D3D12_HEAP_FLAG_SHARED=0x{:x} (existing heap does not allow SHARED per spec)", D3D12_HEAP_FLAG_SHARED.0);
}

fn main() {
    println!("=== D3D12 zero-copy probe ===");
    unsafe {
        let Some(dev) = open_device() else { println!("no device"); return; };
        let _sup = opt16(&dev);
        existing_heaps(&dev);
        gpu_upload_commit(&dev);
        open_heap_from_addr(&dev);
        open_heap_variants(&dev);
        file_mapping_heap(&dev);
        pocb_record(&dev);
    }
}
