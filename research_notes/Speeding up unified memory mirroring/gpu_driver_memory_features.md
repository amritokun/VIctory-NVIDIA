# Windows/D3D12 and NVIDIA GPU/Driver Memory Features for Cheaper Unified-Memory Mirroring (VIctory, RTX 4060 8 GB / PCIe 4.0 x8 / i5-12400F)

Scope note: VIctory mirrors 60-180 MB/frame of CPU-written guest memory into VRAM; it costs ~80 ms/frame of CPU while the GPU sits at ~14% busy. That points to CPU-side work (detection, hashing, detiling, staging writes) as the bottleneck, not PCIe or GPU time. Each section below asks whether a feature cuts CPU time on that path.

Bus math for the target system, derived from the PCIe figures cited in section 1: PCIe 4.0 x16 is about 32 GB/s, so x8 is about 16 GB/s theoretical per direction. 180 MB/frame therefore needs at least ~11 ms of bus time per frame. At 60 fps (10.8 GB/s) that is most of the realistic x8 bandwidth. The ceiling for "upload everything every frame" is close, so cutting the bytes moved matters as much as cutting CPU cost per byte.

---

## 1. D3D12_HEAP_TYPE_GPU_UPLOAD (CPU-writable VRAM via ReBAR)

### Takeaway
GPU upload heaps let the CPU write straight into VRAM (write-combined, uncached), so the separate UPLOAD-to-DEFAULT copy and staging buffer disappear. They do not remove the CPU's write cost, and that cost is often higher than writing system RAM. CPU reads from them are catastrophically slow, and on an 8 GB card every byte counts against the VRAM budget. For VIctory the main gain is removing GPU copy commands and staging bookkeeping; it is not a large CPU saving by itself.

### Cited Findings
- Introduced in Agility SDK 1.710.0-preview (March 2023, Developer Mode only). Retail support came with Agility SDK 1.613.0 and needs Windows 11 Insider build 26080 or later. NVIDIA support began with Game Ready/Studio driver 531.41 on Ampere and newer GPUs, so RTX 40 qualifies. Discrete GPUs need Resizable BAR enabled in BIOS. — [DirectX Dev Blog: Preview Agility SDK 1.710.0](https://devblogs.microsoft.com/directx/preview-agility-sdk-1-710-0/)
- GPUOpen dates retail availability without Developer Mode to Agility SDK 1.613.0 (March 2024). — [GPUOpen: Effective Use of D3D12_HEAP_TYPE_GPU_UPLOAD](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- The spec page still says "GPU upload heaps can only be supported with developer mode enabled". This is preview-era text that the blog's retail update contradicts. — [D3D12 GPU Upload Heaps spec](https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html); contradicted by [DirectX Dev Blog](https://devblogs.microsoft.com/directx/preview-agility-sdk-1-710-0/)
- **Detection:** `CheckFeatureSupport(D3D12_FEATURE_D3D12_OPTIONS16)` and then `GPUUploadHeapSupported`. If it is FALSE, fall back to another path. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- At the driver level, support requires the UMD cap `L1MemoryFullyCpuAccessible`. On discrete GPUs that cap is true only when the entire frame buffer is CPU-visible, so ReBAR must be fully on. — [Spec](https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html)
- **API usage:**
  - Create the resource with `D3D12_HEAP_TYPE_GPU_UPLOAD`, setting `CPUPageProperty` and `MemoryPoolPreference` to UNKNOWN.
  - On a discrete GPU the equivalent custom heap is WRITE_COMBINE + L1. `GetCustomHeapProperties` returns the correct values per adapter.
  - Shared heap flags (`SHARED`, `SHARED_CROSS_ADAPTER`, `ALLOW_DISPLAY`) are not allowed.
  - Reserved/tiled resources cannot be mapped.
  - Opaque-layout (swizzled) textures return no pointer from `Map()`; write them with `WriteToSubresource()`.
  - Source: [Spec](https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html)
- **Usage flow:** call `Map` to get a pointer, write, then use the resource directly with no copy to a DEFAULT heap. The optional `ID3D12ManualWriteTrackingResource::TrackWrite` call helps PIX. — [DirectX Dev Blog](https://devblogs.microsoft.com/directx/preview-agility-sdk-1-710-0/)
- **Textures:** GPU_UPLOAD can hold `D3D12_TEXTURE_LAYOUT_UNKNOWN` textures. `WriteToSubresource` can then upload from system memory and the driver swizzles, which avoids CPU-side swizzling. GPUOpen notes this "may not be the fastest" texture upload method. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- **CPU write performance:**
  - Writes cross PCIe and can be slower than writes to system RAM. On PCIe Gen4 and later they can be the "same order of magnitude" if done well.
  - Use memcpy or sequential forward/backward writes. Avoid random access and large strides.
  - Writes with a stride over 32 DWORDs can be about 2x slower than the same writes to UPLOAD.
  - Source: [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- **CPU reads:**
  - "Never read" from a mapped GPU_UPLOAD pointer. Reads work but are extremely slow. Watch for read-modify-write patterns such as `p[i] += v`. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
  - A CPU read travels PCIe, GPU L2 and VRAM, so latency is much higher than reading a normal upload heap. One bad case was a single `ReadFromSubresource` taking 2.6 ms. — [NVIDIA: Optimizing DX12 Resource Uploads Using CPU-Visible VRAM](https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram)
- **Measured CPU-to-VRAM write throughput:** on an RTX 2080 over PCIe 3.0, CPU writes reached ~15.5 GB/s to system RAM and ~11.6 GB/s to CPU-visible VRAM (via NVAPI), about 40% slower. Reading a 16 MB CPU-visible VRAM buffer took 26.66 ms. — [MJP: GPU Memory Pools in D3D12](https://therealmjp.github.io/posts/gpu-memory-pool)
- **GPU-side benefit:** on an RTX 3080 (Watch Dogs: Legion), moving one vertex buffer from UPLOAD to CPU-visible VRAM cut that draw from 0.2 ms to under 0.01 ms. Overall frame time improved by 0.9%. — [NVIDIA blog](https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram)
- **Synchronization:**
  - No cache flush or barrier is needed for the GPU to see CPU writes made before `ExecuteCommandLists`. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
  - You must not overwrite data the GPU is still reading. Use fences with ring buffers or double/triple buffering. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
  - Persistent mapping is recommended. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- **Budget:**
  - GPU_UPLOAD allocations count against the LOCAL (VRAM) budget; check it with `IDXGIAdapter3::QueryVideoMemoryInfo`. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
  - Going over budget can silently move allocations to system memory, with no explicit control. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
  - WDDM 3.0 requires every CPU-visible allocation to have a system-memory fallback. — [Spec](https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html)
- **Sub-allocation:** use large buffers with at least 64 KB of useful data each and sub-allocate from them, for example with D3D12MA's virtual allocator. Do not create one buffer per small item. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- **Profiling:** in Nsight Systems (2021.3+), "PCIe Read Requests to BAR1" spikes flag CPU reads from these heaps. In Nsight Graphics GPU Trace, "L2 Misses To System Memory" marks candidates to move. — [NVIDIA blog](https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram)

### Inferences
- Windows 11 24H2 is build 26100, which is newer than the 26080 minimum. With a current Agility SDK (1.613+, or any 1.7xx retail) and ReBAR fully active, GPU_UPLOAD should be available on the RTX 4060. Confirm at runtime with OPTIONS16.
- **Cost for VIctory:** today the CPU memcpys into a WC UPLOAD heap and the GPU then copies to DEFAULT. GPU_UPLOAD removes the GPU copy, the copy-command recording and the barriers, plus one VRAM-sized staging ring. The CPU still writes the same bytes, now over PCIe, possibly ~40% slower per byte (MJP measured PCIe 3.0; x8 Gen4 has similar raw bandwidth to x16 Gen3).
- With 180 MB/frame, the CPU write stream to BAR is bounded by the ~16 GB/s x8 link, about 11+ ms of CPU-thread time. Spread across several threads it could overlap.
- **Best fit:** buffers that are written once and read by the GPU in the same frame, such as vertex/index/constant-like guest buffers.
- **Poor fit:**
  - Anything the emulator also reads back on the CPU, such as hash comparisons against the mirror. Hash from guest (WB) memory, never from the mapped pointer.
  - Textures that need detiling. Write detiled output directly into a GPU_UPLOAD buffer and then run a GPU copy/compute into the texture, or have the GPU detile (section 8).
- **"WC_NO_BACK" switch:** this most likely refers to avoiding read-back from WC memory. That is exactly the rule here: keep any shadow copy used for diffing in WB system RAM.
- **8 GB budget:** a game that already uses most of 8 GB risks silent demotion of GPU_UPLOAD memory to system RAM. That would make GPU reads go over PCIe without any warning. Keep GPU_UPLOAD rings small, at tens of MB rather than a full mirror.

### Gaps
- I found no published RTX 40-series or PCIe 4.0 x8 measurements of CPU-to-BAR write throughput. Benchmark this on the target (memcpy with AVX2 stores vs. non-temporal stores into GPU_UPLOAD).
- No source states whether NVIDIA reports `GPUUploadHeapSupported` = TRUE only when the driver's per-app ReBAR profile is active, or whenever ReBAR is on in BIOS. Treat this as untested.

---

## 2. Resizable BAR on NVIDIA: per-application enablement and checking

### Takeaway
ReBAR must be enabled in BIOS (Above 4G Decoding + Re-Size BAR Support, CSM off). Even then, NVIDIA's driver uses a per-game whitelist in its application profiles to decide whether a game benefits from ReBAR. Community tools (NVIDIA Profile Inspector) expose the hidden "rBAR - Feature / Options / Size Limit" profile settings, but none of them are officially documented. For a D3D12 translation layer, the decisive check is the runtime query (OPTIONS16 GPU upload support, or the size of the CPU-visible VRAM segment), not the control panel.

### Cited Findings
- **The whitelist:** NVIDIA's ReBAR game list is described as a driver whitelist of titles tested for automatic ReBAR activation. A forum commenter attributes it to many games having problems with ReBAR. These are secondary sources. — [Wccftech: How to enable ReBAR on NVIDIA](https://wccftech.com/how-to-enable-resizable-bar-for-better-gaming-performance-on-nvidia-gpus/); [Wccftech: enable ReBAR in any game via NVIDIA Inspector](https://wccftech.com/heres-how-you-can-enable-resizable-bar-support-in-any-game-via-nvidia-inspector/)
- **Profile Inspector settings:** the tool exposes "rBAR - Feature", "rBAR - Options" and "rBAR - Size Limit" profile settings. A user reports that the size limit value encodes roughly 1.5 GB by default. Another reports a maximum near 0x60000000 (~1.6 GiB) when GPU-Z shows 32 GiB. NVIDIA has published no documentation for either field. — [NvStrapsReBar discussion #70](https://www.github.com/terminatorul/NvStrapsReBar/discussions/70)
- **Platform prerequisites:** firmware, driver and hardware must all support ReBAR. The Size Limit setting does not add memory. — secondary blog sources summarized in search results ([positioniseverything](https://www.positioniseverything.net/set-rebar-size-to-16gb-in-nvidia-inspector-for-rtx-3060/)). Low-quality source; treat as indicative only.
- **Driver updates:** these can reset the custom profile settings. — same secondary sources; low confidence.
- **Without full ReBAR:** a discrete GPU traditionally exposes a 256 MB CPU-visible window. ReBAR extends that to all of VRAM. AMD's driver already placed some UPLOAD resources in VRAM automatically (Smart Access Memory). — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- **vkd3d-proton's handling of host-visible VRAM (ReBAR) on Vulkan:**
  - It uses ReBAR for UPLOAD heaps by heuristic, with an upper limit, and `VKD3D_CONFIG=no_upload_hvv` disables that. — [vkd3d-proton README](https://github.com/HansKristian-Work/vkd3d-proton)
  - It later limited ReBAR UPLOAD opt-in to cards with more than 8 GB, because gains on 8 GB cards were minimal and VRAM pressure was a concern. — [Tom's Hardware](https://www.tomshardware.com/software/linux/vkd3d-proton-update-improves-openvr-and-nvidia-reflex-performance); [Wccftech](https://wccftech.com/vk3d-proton-update-brings-in-enhanced-openxr-openvr-support-along-with-revamped-proton-rebar/)
  - In one NVIDIA game, disabling host-visible VRAM upload fixed an FPS drop at about 2% extra GPU usage. — [NVIDIA forums](https://forums.developer.nvidia.com/t/performance-regression-with-steam-proton-on-nvidia-only/232018)

### Inferences
- **Practical check on the target:**
  1. GPU-Z "Resizable BAR: Enabled", or NVIDIA Control Panel > System Information > "Resizable BAR: Yes".
  2. In-app, `CheckFeatureSupport(OPTIONS16).GPUUploadHeapSupported`.
  3. Log `QueryVideoMemoryInfo(LOCAL)` alongside it.
- VIctory's process is a custom executable, so it will not match an NVIDIA whitelist profile. If the per-app profile gates anything relevant to D3D12 GPU_UPLOAD (unconfirmed), the user can create a profile for the VIctory exe in Profile Inspector and set the rBAR flags. Treat this as an experiment, not a documented procedure.
- vkd3d-proton's decision to skip ReBAR upload on 8 GB cards is directly relevant: an RTX 4060 8 GB is the case where ReBAR-resident upload memory competes with the game's own VRAM.

### Gaps
- No official NVIDIA documentation exists on what the rBAR profile flags do, or on whether D3D12 `GPUUploadHeapSupported` depends on them. Only community and forum sources were found.
- I found no source for the exact BAR1 size an RTX 4060 reports with ReBAR on. Full ReBAR should expose 8 GB rounded up to a power-of-two BAR, but this is unverified.

---

## 3. Zero-copy: OpenExistingHeapFromAddress / OpenExistingHeapFromFileMapping (D3D12) and VK_EXT_external_memory_host (Vulkan)

### Takeaway
D3D12 can wrap an existing `VirtualAlloc` region (or a file mapping) as a system-memory heap. The GPU then reads guest memory in place over PCIe, which removes the CPU copy entirely. Microsoft states the feature is for diagnostics. The heap is forced to be a cross-adapter system-memory heap, which restricts it to buffers and row-major 2D textures. GPU reads then go over the x8 link at ~10-16 GB/s instead of VRAM's ~272 GB/s. It is plausible as a staging source for GPU-side copy/detile/compare. It is a bad idea for sampling textures or reading vertex data directly.

### Cited Findings
- `ID3D12Device3::OpenExistingHeapFromAddress(pAddress, riid, ppvHeap)` creates a heap in system memory that permits CPU access and "wraps the entire VirtualAlloc region". The heap can be used for placed and reserved resources. "Restrictions may still exist based on the flags that cannot be app-chosen." — [Microsoft Learn: OpenExistingHeapFromAddress](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12device3-openexistingheapfromaddress)
- **Microsoft's stance:** support is queried with `D3D12_FEATURE_DATA_EXISTING_HEAPS.Supported`. Microsoft says "applications should not make use of this feature except for diagnostic purposes". These heaps "only support system-memory heaps with cross-adapter properties, which precludes many optimization opportunities." — [Microsoft Learn: D3D12_FEATURE_DATA_EXISTING_HEAPS](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ns-d3d12-d3d12_feature_data_existing_heaps)
- **Cross-adapter rules:**
  - Cross-adapter sharing is only supported in system memory.
  - Only resources with `D3D12_RESOURCE_FLAG_ALLOW_CROSS_ADAPTER` may be placed on cross-adapter heaps.
  - Row-major layout is allowed for `TEXTURE2D` only.
  - Source: [Microsoft Learn: Shared heaps](https://learn.microsoft.com/en-us/windows/win32/direct3d12/shared-heaps)
- RenderDoc's test suite uses `OpenExistingHeapFromAddress` with a cross-adapter, row-major buffer placed in the heap. — [RenderDoc d3d12_existing_heap.cpp](https://sources.debian.org/src/renderdoc/1.27%2Bdfsg-1/util/test/demos/d3d12/d3d12_existing_heap.cpp)
- **GPU reads from system memory (RTX 2080, PCIe 3.0):**
  - Coalesced shader reads of a 64 MB buffer took ~32x longer from system RAM than from VRAM.
  - Effective system-RAM bandwidth was ~10-12.5 GB/s.
  - Buffers under the GPU's L2 size (~4 MB) hid much of the gap. Small 64 KB buffers showed almost no difference.
  - Non-coalesced reads were a further 3-4x slower for all memory types.
  - Source: [MJP: GPU Memory Pools in D3D12](https://therealmjp.github.io/posts/gpu-memory-pool)
- **PCIe bandwidth:** ~16 GB/s for PCIe 3.0 x16 and ~32 GB/s for PCIe 4.0 x16. — [MJP](https://therealmjp.github.io/posts/gpu-memory-pool)
- **Vulkan equivalent (VK_EXT_external_memory_host):**
  - It imports host allocations into `VkDeviceMemory`. The pointer must meet `minImportedHostPointerAlignment`, and the memory type is implementation-defined, queried with `vkGetMemoryHostPointerPropertiesEXT`. — [Vulkan refpage](https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_external_memory_host.html)
  - A SwiftShader commit says 4096 is the alignment "reported by practically all other implementations". — [SwiftShader commit](https://swiftshader.googlesource.com/SwiftShader/+/39787acc39ae7468e4f6e699ab0ecd611f85406b%5E%21)
  - A VM project described copying from guest-mapped buffers as a "very large point of contention". It used this extension to import guest pointers directly, but gave no measurements. — [Qualcomm developer forum](https://developer.qualcomm.com/forum/qdn-forums/software/adreno-gpu-sdk/68161)

### Inferences
- **How VIctory could use it:**
  1. Allocate guest memory (or the hot ranges) with `VirtualAlloc`, page- or 64 KB-aligned.
  2. Wrap it once with `OpenExistingHeapFromAddress`.
  3. Place large cross-adapter buffers over it.
  4. Each frame, record `CopyBufferRegion` from the guest-backed buffer into DEFAULT resources for only the dirty ranges.
  
  The CPU never touches the bytes; the copy engine pulls them over PCIe. That removes the CPU memcpy and staging cost (the likely bulk of the 80 ms if memcpy-heavy), but not the detection or hashing cost.
- **Detiling:** a compute shader reads the guest-backed buffer (as an SRV/raw buffer) and writes the detiled texture into VRAM. CPU detiling disappears and the GPU's 86% idle time is put to use.
- **Do not sample or draw directly from it.** At ~32x the read cost of VRAM, and with the RTX 4060 on only x8, per-frame bandwidth would collapse. Use it strictly as a copy/compute source that reads each dirty byte once.
- **Unsupported territory:** because the feature is officially diagnostic-only, NVIDIA driver performance and stability under heavy use is not guaranteed. Mapping a whole multi-GB guest space as one heap may hit driver limits on pinned memory, since the pages must be locked. Benchmark and keep a fallback.
- **Coherency:** the GPU must read the guest bytes while the guest CPU is not writing them. Otherwise the copy is torn. Copies must happen at a sync point, such as after guest submission or a fence.
- This is the closest analog to how emulators on unified-memory consoles avoid the CPU copy. No direct emulator write-up was found to confirm it.

### Gaps
- No emulator (Xenia, RPCS3, Dolphin, Ryujinx/yuzu) documentation was found in this search confirming use of OpenExistingHeapFromAddress or external_memory_host, or reporting performance. Inspect their source directly (e.g. RPCS3 `VKHelpers`/host buffer, Dolphin `VKStreamBuffer`).
- I found no documented size limit or alignment for OpenExistingHeapFromAddress beyond "wraps the entire VirtualAlloc region".
- No measurements exist of copy-engine throughput from a system-memory cross-adapter heap on PCIe 4.0 x8.

---

## 4. Write-combined vs write-back upload memory, memcpy and non-temporal stores

### Takeaway
UPLOAD and GPU_UPLOAD memory is write-combined (uncached). Sequential writes are fast; reads are 4x to 1000x+ slower. Any code that reads, compares or does read-modify-write against a mapped pointer must instead work on a WB (cached) copy. CPU writes to system RAM ran ~15.5 GB/s and to VRAM over the BAR ~11.6 GB/s (MJP, PCIe 3.0), so ~180 MB costs roughly 11-16 ms of single-thread write time on its own.

### Cited Findings
- Upload-heap pages are write-combined, which means fast CPU writes but slow uncached CPU reads. NVIDIA recommends keeping a separate CPU-memory buffer and doing one memcpy into the upload heap when updates are finished. — [NVIDIA blog](https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram)
- **MJP's measurements (16 MB buffer):**
  - Writes: ~15.5 GB/s to system RAM and ~11.6 GB/s to CPU-visible VRAM. Cached and uncached writes performed similarly.
  - Reads: uncached system RAM took ~4 ms, about 4x the write time. Cached reads were ~60x faster. CPU-visible VRAM reads took 26.66 ms.
  - Guidance: fill GPU memory with sequential memcpy-style writes and never read CPU-visible VRAM.
  - Source: [MJP](https://therealmjp.github.io/posts/gpu-memory-pool)
- Writes to GPU_UPLOAD with a stride over 32 DWORDs can be 2x slower than to UPLOAD, so random-access patterns are penalized more. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- **D3D12 custom heaps:**
  - Custom heaps can request WRITE_BACK or WRITE_COMBINE CPU page properties with L0. — [Spec](https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html)
  - On discrete GPUs, upload heaps are WRITE_COMBINE + L0. — [Spec](https://microsoft.github.io/DirectX-Specs/d3d/D3D12GPUUploadHeaps.html)
  - A forum answer notes that the WC buffers must be flushed with a CPU fence instruction before GPU use. This is a forum claim, not an official one. — [gamedev.net thread](https://gamedev.net/forums/topic/666986-direct3d-12-documentation-is-now-public?page=6)

### Inferences
- **Diffing and hashing:** keep the "last uploaded" shadow copy, and any data used for diffing or hashing, in WB memory. Most likely this is what "WC_NO_BACK" protects.
- **Detiling into WC memory:** write each output cache line (64 B) contiguously and sequentially. Detilers that scatter writes (Morton/tiled to linear) should write into a WB scratch buffer and then memcpy, or detile into WC only when output order is linear.
- **Non-temporal (streaming) stores (`_mm256_stream_si256`) followed by `_mm_sfence`:**
  - For WC destinations they behave like ordinary WC writes.
  - For WB staging buffers larger than the LLC (12400F: 18 MB L3), they avoid read-for-ownership traffic and cache pollution.
  - They are a reasonable option for copies of 180 MB/frame.
  - None of the fetched sources cover this; it is general x86 knowledge and needs benchmarking.
- **Parallelism:** a single core cannot saturate the memory bus. Splitting the copy and detile across the 12400F's 6 P-cores/12 threads (rayon) is likely to give a larger CPU-time win than any heap-type change.

### Gaps
- No authoritative source on MOVNT/streaming-store gains for D3D12 upload heaps on Alder Lake was found. Microbenchmark plain memcpy vs AVX2 NT stores into UPLOAD, GPU_UPLOAD and WB custom heaps on the target.
- MJP's numbers are from PCIe 3.0 with Zen 3. Alder Lake with DDR4/DDR5 and PCIe 4.0 x8 will differ.

---

## 5. Copy queue / async copy, CopyBufferRegion batching, tiled resources and UpdateTileMappings

### Takeaway
A dedicated COPY queue overlaps PCIe transfers with graphics work. It is tuned for PCIe throughput, not VRAM-to-VRAM copies. Batch dirty ranges into few large copies. Tiled resources plus UpdateTileMappings can remap pages, but the OS/driver overhead is significant: put it on an async copy queue at 2 MB granularity. CPU cost here comes mainly from recording many tiny copy commands and from fence synchronization.

### Cited Findings
- **Copy queue results (RTX 2080):**
  - Moving a 16 MB per-frame upload from DIRECT to a COPY queue shortened the frame by 1.2 ms.
  - Critical uploads sharing PCIe with background uploads went from ~1.2 ms to ~2.43 ms.
  - A second COPY queue helped separate critical from background uploads.
  - Source: [MJP](https://therealmjp.github.io/posts/gpu-memory-pool)
- **Queue choice:**
  - Use graphics or compute queues for VRAM-to-VRAM copies; the copy queue is optimized for PCIe.
  - Copy shaders can beat copy commands for small data because they run in parallel and avoid implicit barriers.
  - Source: [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- Copy queues run concurrently, but cross-queue fence synchronization "may be complicated to implement and may have significant overhead". — [NVIDIA blog](https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram)
- **NVIDIA "Advanced API Performance: Memory and Resources" guidance:**
  - Create resources off the critical path and reuse heaps through placed and reserved resources.
  - Align placed and tiled updates to 2 MB.
  - Move all `UpdateTileMappings` calls to an asynchronous copy queue to hide OS scheduling and submission costs.
  - Avoid explicit unmapping (NULL heap or `D3D12_TILE_RANGE_FLAG_NULL`), which forces the driver to iterate all mappings.
  - Expect CPU and GPU cost from page-table updates when calling `MakeResident`.
  - Don't repeatedly create and destroy resources.
  - Source: [NVIDIA: Advanced API Performance: Memory and Resources](https://developer.nvidia.com/blog/advanced-api-performance-memory-and-resources/)
- Reserved resources reserve virtual address space without physical backing. `UpdateTileMappings`, `CopyTileMappings` and `CopyTiles` are the primitives for page-level remapping. — [Microsoft Learn: Memory management / reserved resources](https://learn.microsoft.com/en-us/windows/win32/direct3d12/memory-management-strategies)

### Inferences
- **Coalesce dirty pages:** merge adjacent dirty 4 KB pages into runs before recording `CopyBufferRegion`. Thousands of 4 KB copies cost far more CPU in recording than a few hundred multi-hundred-KB copies, and the GPU sees each copy as a separate operation.
- **Single-copy design:** use one big persistently mapped UPLOAD ring (or GPU_UPLOAD or an existing-heap source), and give one COPY queue a single command list per frame that copies all dirty runs into a single large DEFAULT "guest mirror" buffer. Textures are then produced from that buffer by a compute detile pass on the direct/compute queue.
- **Tiled resources for the mirror:** a 2 MB minimum update granularity and OS-level costs make per-frame remapping of many small guest pages a poor fit. Tiled resources suit a sparse mirror whose mappings rarely change; for per-frame data movement, use plain copies.

### Gaps
- No RTX 40-specific copy-engine throughput figures or per-command CPU costs for `CopyBufferRegion` recording were found. Profile with PIX or Nsight Systems.

---

## 6. DirectStorage 1.2+/GPU decompression: relevance to the guest's own streaming

### Takeaway
DirectStorage's GPU decompression path uses a compute queue and copy queues to place decompressed data straight into D3D12 resources. It only helps if VIctory intercepts the guest's DirectStorage requests and maps them to host DirectStorage targets in GPU resources. It does not help with the general "CPU-written guest memory" mirror, and the guest .rpf data may not use GDeflate.

### Cited Findings
- **Staging and data flow:**
  - DirectStorage uses a system-memory staging buffer and an upload-heap staging buffer.
  - For VRAM destinations, decompressed output goes to an upload heap and then to the resource.
  - For memory destinations, data goes into the caller's buffer and is decompressed on the CPU.
  - Source: [DirectStorage DeveloperGuidance.md](https://github.com/microsoft/DirectStorage/blob/main/Docs/DeveloperGuidance.md)
- **GPU decompression (1.1+):** it uses a compute queue and two copy queues. It applies to buffer, texture-region, multiple-subresource and tile destinations; memory destinations fall back to the CPU. — [DirectX Dev Blog: DirectStorage 1.1](https://devblogs.microsoft.com/directx/directstorage-1-1-now-available/)
- **1.2 and 1.3:** 1.2 moved the post-decompression copy to the compute queue on GPUs where that is faster. 1.3 adds `EnqueueRequests` and the `DSTORAGE_DESTINATION_MULTIPLE_SUBRESOURCES_RANGE` destination. — [DirectX Dev Blog: DirectStorage 1.3](https://devblogs.microsoft.com/directx/directstorage-1-3-is-now-available)

### Inferences
- The Xbox game issues DirectStorage reads into guest (unified) memory. VIctory then sees those bytes as "CPU-written guest memory" and re-uploads them.
- **Possible optimization:** hook the guest DirectStorage requests. Where the destination is later consumed only by the GPU (texture or vertex data), also issue a host DirectStorage request with a D3D12 buffer destination into the mirror. Then mark those guest pages as already GPU-resident and clean, which skips the hash/upload.
  - This is complex because guest addresses must map to host mirror offsets, and the GPU-side data must be detiled if the guest stores swizzled data.
  - Xbox compression formats (BCPack/Zlib/Kraken) differ from GDeflate; host GPU decompression only helps for GDeflate. That is unverified for this title.
- **Cheaper variant:** at minimum, mark pages written by DirectStorage completions as "bulk dirty". They can then take the large-copy path without per-page hashing.

### Gaps
- I did not determine whether the game's .rpf DirectStorage payloads use GDeflate, Zlib or BCPack/hardware formats on Series. This requires inspecting the guest's DirectStorage request flags.

---

## 7. Hardware-accelerated GPU scheduling (HAGS)

### Takeaway
HAGS moves WDDM scheduling to a GPU-side processor and reduces CPU submission and scheduling overhead. Most apps already hide those costs by batching, so measured gains are usually small. HAGS will not address an 80 ms CPU memory-mirroring cost. It matters mainly if VIctory submits many small command lists or fences per frame.

### Cited Findings
- WDDM's scheduling approach had fundamental limits on submission overhead and latency. HAGS offloads most scheduling to a GPU scheduling processor when the hardware and driver support it, and most apps hide scheduling cost through buffering. — [DirectX Dev Blog: Hardware Accelerated GPU Scheduling](https://devblogs.microsoft.com/directx/hardware-accelerated-gpu-scheduling/)
- Tests on an RTX 2080 Ti with an i9-9900K showed little change. Tom's Hardware argues low-end CPUs may benefit more. — [Tom's Hardware](https://www.tomshardware.com/news/microsoft-explains-gpu-hardware-scheduling-aims-to-improve-input-lag)
- Some driver and GPU configurations see instability or drops with HAGS. This is a low-authority source. — [pcbuildadvisor](https://www.pcbuildadvisor.com/what-is-hardware-accelerated-gpu-scheduling-complete-2026-guide/)
- DLSS Frame Generation requires HAGS. That is relevant to the repo's PLAY_FRAMEGEN HAGS check, per recent commit context. This is general knowledge, not fetched in this session.

### Inferences
- Keep HAGS on (it is required for frame generation anyway). Expect at most a marginal CPU gain, through cheaper `ExecuteCommandLists` and `Signal`/`Wait`. Reduce submissions per frame regardless.

### Gaps
- No measured data on HAGS and copy-queue fence latency for RTX 40 was found.

---

## 8. GPU-driven change detection (GPU compare/hash) and GPU detiling

### Takeaway
The GPU is ~86% idle and has ~272 GB/s VRAM bandwidth, while the CPU is saturated. Moving compare, hash and detile work to the GPU is the most promising direction. The catch is that the GPU must first see the new guest bytes, which still costs PCIe bandwidth: either the whole candidate range is uploaded, or it is read via zero-copy. GPU compare only saves CPU if it replaces CPU hashing without making the CPU upload more.

### Cited Findings
- **Compute vs copy commands:** custom copy or compute shaders can run in parallel with other work and avoid the implicit barriers that copy commands add. — [GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- **GPU reading system memory:**
  - The GPU reads system memory at ~10-12.5 GB/s effective (PCIe 3.0 x16 test). Coalescing matters: non-coalesced reads cost 3-4x more. — [MJP](https://therealmjp.github.io/posts/gpu-memory-pool)
  - On PCIe 4.0 x8 the raw link is similar (~16 GB/s), derived from MJP's per-generation figures.

### Inferences
- **Option A: GPU compare after upload.** The CPU memcpys candidate pages (those write-watched or marked dirty by page protection) into the upload ring without hashing. A compute shader compares them with the VRAM mirror, writes changed-page bitmasks, and updates the mirror and detiled textures. This saves CPU hashing time but uploads all candidate bytes. It suits the case where hashing, not memcpy, dominates the 80 ms.
- **Option B: GPU compare via zero-copy (section 3).** The compute shader reads candidate pages straight from the guest-backed system-memory heap and compares them against the VRAM mirror. There is no CPU touch at all. The cost is PCIe read bandwidth (~11 ms per 180 MB on x8) plus the "diagnostic-only" support risk.
- **Option C: cheaper CPU detection.**
  - Use `GetWriteWatch`/`ResetWriteWatch` (MEM_WRITE_WATCH) or page-protection faults so that only truly written pages are considered, then skip hashing for those pages. A page known to be written is uploaded unconditionally.
  - This trades bandwidth for CPU and works well once uploads are cheap (GPU_UPLOAD, copy queue, parallel memcpy).
  - D3D12 also has `D3D12_HEAP_FLAG_ALLOW_WRITE_WATCH` for custom heaps. — [Microsoft Learn: memory management](https://learn.microsoft.com/en-us/windows/win32/direct3d12/memory-management-strategies)
- **GPU detiling:** upload tiled guest bytes linearly as a buffer, then detile with a compute shader into the host texture, or reinterpret the layout directly. This removes the CPU detile pass entirely and is standard practice in console emulators (Xenia does GPU-side texture untiling, from general knowledge, not fetched here).
- **Readback costs:** a GPU-produced dirty mask that the CPU must read back requires a readback heap and a fence wait, adding about 1 frame of latency. Keep decisions GPU-side where possible. For example, the compute shader both detects and applies the changes, so the CPU never needs the mask.

### Gaps
- No published emulator measurements of GPU-side hashing vs CPU hashing for unified-memory mirroring were found in this session.
- Xenia's D3D12 shared-memory design (512 MB guest buffer, tiled/sparse mapping, page-watch upload) could not be confirmed from sources in this search. Reading its source (`xenia/gpu/d3d12/d3d12_shared_memory.cc`) is recommended as a reference design.
