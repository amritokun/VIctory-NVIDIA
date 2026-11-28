# Cutting CPU cost of texture/buffer refresh: GPU detiling, cheaper change detection, CPU/threading tricks

Context reminder: VIctory (Rust/D3D12) spends about 70 ms of CPU per frame (across threads) on texture refreshes ("reading, hashing and detiling" title memory) and about 45 ms on buffer copies. It hashes with blake3 plus FNV-like fingerprints, and most refresh checks find nothing changed. Host: RTX 4060, i5-12400F.

## How do emulators move texture detiling and format conversion to the GPU (shadPS4, Xenia, Yuzu, others), and with what results?

### Takeaway
Both shadPS4 (AMD GCN tiling, the same family as the Xbox Series' RDNA2) and Xenia upload *raw tiled guest bytes* and detile them in compute shaders. Neither detiles on the CPU, so the CPU's job shrinks to "copy dirty bytes into a GPU-visible buffer". Xenia goes further: it mirrors guest physical memory into one GPU buffer, updated per page, and texture loads are compute dispatches reading from that buffer. I found no published before/after ms numbers for the GPU-detiling switch.

### Cited Findings
- shadPS4 `TileManager::DetileImage` detiles with a Vulkan **compute pipeline** (`cmdbuf.dispatch(dim_x,1,1)`). There is a reverse `TileImage` for writing back/downloading. The file has no CPU detiling fallback: non-tiled images pass through unchanged. — [shadPS4 tile_manager.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/texture_cache/tile_manager.cpp)
- shadPS4 binds the raw tiled data as a **storage buffer** (input), writes linear output into a staging buffer from the staging pool, and passes per-mip layout parameters through a uniform buffer. Descriptors use push descriptors (bindings 0/1 = SSBOs, 2 = UBO). — [shadPS4 tile_manager.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/texture_cache/tile_manager.cpp)
- shadPS4 picks the shader by bits per element (8/16/32/64/96/128) and by micro- vs macro-tiled array mode. Macro-tiling parameters (bank width/height, number of banks, pipe config, tile split, macrotile aspect) are **specialization constants** (12 entries for macro, 4 for micro). Pipelines are cached in `tiling_pipelines`, keyed by `TilingKey{tile mode, bpp, samples, tiler/detiler}`. Block-compressed formats are detiled at block granularity (pitch/height divided by 4). — [shadPS4 tile_manager.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/texture_cache/tile_manager.cpp)
- Xenia's texture cache does not read guest memory for textures directly. It calls `shared_memory().RequestRange(...)` to make the guest ranges resident in the GPU-side shared-memory buffer, then runs a "load shader" chosen from `load_shader_info_` (for example `k8bpb`, `kDXT1ToRGBA8`, `kDepthFloat`). Untiling and format conversion are therefore GPU shader work that reads from mirrored guest memory. — [Xenia texture_cache.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/texture_cache.cc)
- Xenia detects texture changes by **memory watches, not hashing**. After a load, `MakeUpToDateAndWatch` registers `WatchMemoryRange` on the base and mip ranges. A CPU write sets `base_outdated_`/`mips_outdated_` and the global `texture_became_outdated_` flag, and the texture is reloaded on next use. — [Xenia texture_cache.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/texture_cache.cc)
- Xenia's shared memory keeps per-page bitmasks in 64-page blocks (`valid`, `valid_and_gpu_written`). `RequestRange` uses bit scans to merge contiguous invalid pages into `(start,length)` runs and hands them to `UploadRanges`, so the work scales with the number of runs, not pages. Host memory for the buffer can be allocated sparsely and lazily. — [Xenia shared_memory.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.cc)
- Measured granularity trade-off in Xenia: invalidation is widened (up to 256 KB with 4 KB pages) because "It's a lot cheaper to upload some excess data than to catch access violations". A code comment reports 3 ms vs 0.7 ms of CPU game-code time per frame at 64 KB vs 256 KB granularity, in a software-rendered game that ran at 4 FPS with 4 KB callbacks. — [Xenia shared_memory.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.cc)
- D3D12 itself only defines standard layouts ("standard swizzle", 64KB_UNDEFINED/STANDARD_SWIZZLE). These are not AMD GFX10 swizzle modes, so guest tiling cannot be handed to D3D12 directly and needs a custom detile shader. — [Microsoft: UMA optimizations / Standard Swizzle](https://learn.microsoft.com/en-us/windows/win32/direct3d12/default-texture-mapping)

### Inferences
- Recommended architecture for VIctory, following the Xenia/shadPS4 model: (1) keep a GPU-resident mirror (or a per-resource raw buffer) of tiled guest bytes, (2) on change, copy only the dirty byte ranges, with no CPU detiling, (3) dispatch a compute shader per (swizzle mode, bpp) that writes either straight into the texture via UAV or into a buffer followed by `CopyTextureRegion`. This removes detiling and format conversion from the 70 ms entirely and leaves a memcpy at memory bandwidth.
- GFX10 swizzle modes (`SW_64KB_R_X`, `SW_4KB_S`, `SW_64KB_D_X`, ...) are address-bit equations, which suits a compute shader well: each thread computes its element's tiled offset with bit math. The equations can be specialization/root constants per mode, as shadPS4 does for GCN parameters.
- On the RTX 4060 the GPU cost is small: a texture of a few MB at ~272 GB/s VRAM bandwidth is on the order of tens of µs. This is a back-of-envelope estimate, not measured.

### Gaps
- No published ms/frame numbers for "CPU detile → GPU detile" in shadPS4 or Xenia were found (PR descriptions not reached within the budget).
- Yuzu's `block_linear_unswizzle_2d.comp` (Tegra block-linear on GPU) exists, but its GitHub mirror returned HTTP 451, so it is not verified here. Ryujinx, RPCS3 and Cemu implementations were not researched within the tool budget.
- shadPS4's GFX10+ (PS5-style swizzle mode) support was not verified; the file shows GCN array modes and macro-tile parameters.

## How can changes be detected more cheaply than hashing whole resources?

### Takeaway
The biggest win is to **not hash at all when write-tracking can prove "unchanged"**: watch pages (Xenia-style protection callbacks, or `GetWriteWatch`) and only re-read, hash or upload dirty ranges. When a hash is still needed, blake3 is the wrong tool. It is a cryptographic hash running at ~4.4 GB/s single-thread (AVX2), while XXH3 runs at ~59 GB/s (AVX2, in cache), which means hashing becomes memory-bandwidth-bound instead of compute-bound.

### Cited Findings
- Benchmark table (i7-9700K, clang 10, ~100 KB in-cache input; large-data GB/s). The page gives no unit for the small-data column, so it is shown as given:

  | Hash | GB/s (large) | Small-data figure |
  |---|---|---|
  | XXH3 AVX2 | 59.4 | 133.1 |
  | XXH3 SSE2 | 31.5 | 133.1 |
  | XXH128 AVX2 | 57.9 | 118.1 |
  | MeowHash (AES) | 58.2 | 52.5 |
  | ahash (AES) | 22.5 | 107.2 |
  | City64 | 22.0 | 76.6 |
  | XXH64 | 19.4 | 71.0 |
  | CRC32C (hardware) | 13.0 | 57.9 |
  | Blake3 AVX2 | 4.4 | 8.1 |
  | Blake3 SSE2 | 2.4 | 8.1 |

  — [xxHash wiki: Performance comparison](https://github.com/Cyan4973/xxHash/wiki/Performance-comparison)
- The same project lists a RAM sequential-read baseline of 28.0 GB/s: for data not already in cache, XXH3 is limited by memory bandwidth, not by hash speed. — [xxhash.com](https://xxhash.com/)
- BLAKE3 is fast *for a cryptographic hash*: SIMD backends (SSE2/SSE4.1/AVX2/AVX-512), multithreading via the `rayon` feature, and a published benchmark at 16 KiB inputs. — [BLAKE3 repo](https://github.com/BLAKE3-team/BLAKE3). eBACS measures ~0.95–1.7 cycles/byte on various amd64 machines. — [bench.cr.yp.to (example machine)](https://bench.cr.yp.to/results-hash/amd64-alder2,big.html)
- Windows write tracking: `VirtualAlloc(MEM_WRITE_WATCH)` + `GetWriteWatch` returns the pages written since allocation or since the last reset. `WRITE_WATCH_FLAG_RESET` resets atomically within the call. With a separate `ResetWriteWatch`, "you must ensure that no threads write to the region during the interval between the GetWriteWatch and ResetWriteWatch calls. Otherwise, there may be written pages that you do not detect." — [Microsoft Learn: GetWriteWatch](https://learn.microsoft.com/en-us/windows/win32/api/memoryapi/nf-memoryapi-getwritewatch)
- Xenia's watches are one-shot range callbacks bucketed by address. Invalidation is widened to coarse ranges, because access-violation callbacks cost more than uploading extra bytes (3 ms → 0.7 ms per frame example in the first section). — [Xenia shared_memory.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.cc)

### Inferences
- Hierarchy to apply per refresh check, cheapest first:
  1. **Dirty-bit check**: if write tracking (GetWriteWatch with RESET, or a guard-page/protection scheme) reports no page in the resource's range as written, skip it with no reads and no hash. Since "most checks find nothing changed", this should remove the bulk of the 70 ms.
  2. **When dirty, skip hashing**: write tracking already proves a *possible* change, so just re-upload the dirty pages. Hash only to dedupe "rewritten with identical bytes", and only if re-upload cost is higher than hash cost.
  3. **If hashing is still needed**: replace blake3 with XXH3-64/128 (`xxhash-rust` or `twox-hash` crates) and hash per 4 KB/64 KB page so only dirty pages are re-hashed and stored per-page. Collision resistance against an adversary is not needed here.
  4. **Sampling / partial fingerprint** (first/last/strided cache lines) is acceptable only as a pre-filter. It can miss changes, so pair it with periodic full verification.
- Rough arithmetic for scale (inference): hashing 100 MB/frame with blake3 single-thread ≈ 23 ms; with XXH3 the hash is limited by DRAM at ~28 GB/s ≈ 3.6 ms. That is a ~6x reduction from swapping the hash alone, before any dirty tracking.
- GPU-side compare (upload, then compare on GPU) still pays the full CPU→GPU copy, so it only helps if the upload is already happening. It is not a substitute for dirty tracking.
- Caveat: `MEM_WRITE_WATCH` must be specified at `VirtualAlloc` time, so the guest memory reservation has to be created with it. Whether it combines with `MEM_LARGE_PAGES` is not documented on either page found. Treat it as likely incompatible (large pages are locked, non-pageable allocations) until tested.

### Gaps
- No primary benchmark on Alder Lake / Golden Cove specifically for XXH3 vs blake3 vs CRC32C. Numbers above are from an i7-9700K (Coffee Lake), so absolute values differ.
- The cost of `GetWriteWatch` itself on large regions (it is a kernel call walking page tables) was not found. It should be measured over the guest RAM size.
- No source found on Xbox-Series-emulation-specific write tracking.

## Which x86 memory-copy optimizations apply (AVX2 memcpy, non-temporal stores, rep movsb/ERMSB/FSRM, WC memory, large pages)?

### Takeaway
For copies into D3D12 UPLOAD or GPU_UPLOAD (write-combined) memory: write sequentially, never read back from the mapped pointer, and do read-modify-write in normal cached memory before one memcpy. Large pages reduce TLB misses but are locked/non-pageable, must be allocated once at startup, and probably rule out `MEM_WRITE_WATCH`. FSRM/ERMSB make `rep movsb` competitive, but there are documented slow corner cases.

### Cited Findings
- UPLOAD and GPU_UPLOAD heaps are write-combined: "fast CPU write performance, but slow uncached CPU read performance". NVIDIA recommends doing read/write work in separate CPU memory and then one `memcpy` into the upload heap. — [NVIDIA: Optimizing DX12 resource uploads using CPU-visible VRAM](https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram)
- NVIDIA measured a vertex buffer's GPU time dropping from 0.2 ms to under 0.01 ms when moved to a GPU upload heap (Watch Dogs: Legion, RTX 3080). Nsight Systems caught a 2.6 ms `ReadFromSubresource` CPU readback from an upload heap. GPU upload heaps need Resizable BAR. — [NVIDIA blog](https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram)
- AMD: use `memcpy()` from normal memory or sequential writes. Writes with stride above 32 DWORDs can be ~2x slower. Reads such as `pMappedPtr[i] += v;` are "extremely slow". Check `D3D12_OPTIONS16::GPUUploadHeapSupported`; persistent mapping is safe. Use double/triple/ring buffering with fences. Writing directly avoids an extra copy buffer and copy operation. — [AMD GPUOpen: Effective use of D3D12_HEAP_TYPE_GPU_UPLOAD](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- Mesa's d3d12 driver also notes UPLOAD memory is write-combined and must not be used for readback. — [Mesa MR 8095](https://gitlab.freedesktop.org/mesa/mesa/-/merge_requests/8095)
- FSRM (Fast Short REP MOV, from Ice Lake client onward) speeds up `rep movsb` for 1–128 byte copies, and implies ERMS. Linux switched short memmove to `rep movsb` when FSRM is present. — [LKML: x86/cpufeatures FSRM](https://lore.kernel.org/lkml/20191212225210.GA22094@zn.tnic/T/)
- Caveats: FSRM `rep movsb` hits a slow case "an order of magnitude slower" for certain short-distance overlaps. — [LKML memmove patch](https://lore.kernel.org/all/20211117210245.843374-1-goldstein.w.n@gmail.com/T/). A 2025 report says Sapphire Rapids still prefers a loop up to at least 256 bytes. — [LKML 2025](https://lkml.iu.edu/2511.3/06875.html)
- Large pages: they need `SeLockMemoryPrivilege`, size and alignment must be multiples of `GetLargePageMinimum`, and the memory "is always read/write and nonpageable". Large pages "must be reserved and committed as a single operation". They are hard to obtain after the system has been running a while because of fragmentation, so "allocate all large pages one time, at startup". — [Microsoft Learn: Large-Page Support](https://learn.microsoft.com/en-us/windows/win32/memory/large-page-support)

### Inferences
- "Always read/write" (from the large-page doc) means `VirtualProtect`-based write trapping (Xenia-style protection callbacks) does not work on large-page guest memory. Large pages and protection-based dirty tracking are therefore effectively mutually exclusive. If dirty tracking delivers the expected win, it is worth more than the TLB gain. One option: put large pages only on CPU-side scratch/staging buffers that are not tracked.
- Copies into WC upload memory: the bottleneck is usually the write-combine buffers and PCIe/DRAM, not instruction choice. A plain `copy_from_slice` (which Rust lowers to `memcpy`; on MSVC CRT that is a vectorized/ERMSB path) writing sequentially is typically fine. Non-temporal (`_mm256_stream_si256`) stores mainly help when the *destination is cached memory* you won't read soon, such as large staging buffers that are not WC, because they avoid read-for-ownership and cache pollution. Into WC memory, ordinary stores already combine.
- On the RTX 4060 (PCIe 4.0 x8), check ReBAR. If `GPUUploadHeapSupported` is true, write dirty ranges straight into a GPU_UPLOAD mirror buffer and skip the staging-plus-copy-queue hop.
- 45 ms of buffer copies is far above bandwidth limits (at ~20 GB/s effective it would mean ~900 MB/frame). The time is most likely per-copy overhead, reads from WC memory, redundant full-resource copies, or page faults, not raw memcpy speed. Profile before tuning instructions.

### Gaps
- No primary measured numbers found for non-temporal vs regular stores into D3D12 upload heaps on Alder Lake.
- No primary source for Alder Lake AVX2 memcpy vs `rep movsb` crossover sizes.
- `MEM_WRITE_WATCH` + `MEM_LARGE_PAGES` compatibility is not documented in the pages fetched.

## How should threading be organized (work-stealing, core pinning, pipelining, buffering)?

### Takeaway
The i5-12400F is **not a hybrid CPU**: Intel lists 6 P-cores, 0 E-cores and 12 threads. P/E-core pinning and hybrid NUMA/cache effects therefore don't apply. Focus instead on removing work (dirty tracking), parallelizing what remains across ~6 workers, and pipelining uploads with fences and ring buffers.

### Cited Findings
- i5-12400F: 6 Performance-cores, 0 Efficient-cores, 12 threads, 18 MB L3, up to 4.4 GHz, Golden Cove. — [Intel ARK](https://www.intel.com/content/www/us/en/products/sku/134587/specifications.html); [TechPowerUp review](https://techpowerup.com/review/intel-core-i5-12400f)
- BLAKE3's Rust crate supports multithreading via the `rayon` feature. The work-stealing pool is already a dependency option. — [BLAKE3 repo](https://github.com/BLAKE3-team/BLAKE3)
- GPU-upload writes must happen before the command list is queued, and the CPU must wait on a fence before overwriting; double/triple buffering or a ring buffer is recommended. — [AMD GPUOpen](https://gpuopen.com/learn/using-d3d12-heap-type-gpu-upload/)
- An async COPY queue needs fence sync that "can be complicated and carry significant overhead". A CPU thread writing directly to a GPU upload heap avoids this. — [NVIDIA blog](https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram)
- Xenia guards all shared-memory state with a single `global_critical_region_` and runs callbacks under the lock. It keeps this cheap by batching at 64-page-block granularity. — [Xenia shared_memory.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.cc)

### Inferences
- With 6 physical cores shared with the game's own threads, a `rayon` `par_iter` over dirty resources (not over all resources) is appropriate. Size the pool below 12 so the guest's threads are not starved. Use `with_min_len` so tiny resources are batched per task.
- Avoid a global mutex per refresh: build per-thread lists of dirty ranges, then merge them, Xenia-style run coalescing.
- Pipeline: frame N's CPU thread collects dirty ranges and memcpys into ring slot N%3 while the GPU detiles from slot (N-1)%3. Fence per slot.
- "70 ms across threads" may hide synchronization stalls. Measure wall-clock critical-path time vs summed thread time.

### Gaps
- No primary source on rayon overhead for this workload; no measured numbers on thread pinning on Windows for emulators.

## What profiling methodology finds the hot spots?

### Takeaway
Use a CPU sampling or instrumentation profiler (Tracy zones or Superluminal) to split the 70 ms into read / hash / detile / lock-wait. Use Nsight Systems to catch CPU reads from upload heaps and PCIe traffic, and PIX timing captures for D3D12 queue overlap.

### Cited Findings
- Nsight Systems with GPU metrics exposed a 2.6 ms CPU readback (`ReadFromSubresource`) from a GPU upload heap via high PCIe BAR1 read traffic. Nsight Graphics GPU Trace identifies upload-heap candidates. — [NVIDIA blog](https://developer.nvidia.com/blog/optimizing-dx12-resource-uploads-to-the-gpu-using-cpu-visible-vram)

### Inferences
- Instrument each refresh with Tracy zones (`tracy-client` crate) named by stage, plus counters for bytes scanned, bytes hashed, bytes uploaded and resources skipped. The ratio "bytes hashed / bytes actually changed" directly quantifies the waste dirty tracking would remove.
- Superluminal (sampling, good Rust symbol support on Windows) is useful for finding hot loops inside the detile and hash code without instrumentation.
- Use a PIX timing capture to check whether copy/compute work overlaps the graphics queue once detiling moves to the GPU.

### Gaps
- Tracy, Superluminal and PIX documentation were not fetched within the tool budget; these recommendations rest on general practice, not cited sources.
