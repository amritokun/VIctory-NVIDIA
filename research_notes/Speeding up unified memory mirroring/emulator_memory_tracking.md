# How emulators keep guest unified memory coherent with host discrete-GPU memory (buffer/texture cache write-tracking and invalidation)

Scope: Xenia, RPCS3, yuzu/Eden (and the Ryujinx family), Citra/Azahar, Dolphin, PCSX2, Cemu, Vita3K, and especially shadPS4 (an AMD GCN guest). The goal is to find techniques that carry over to VIctory (Rust/D3D12, Xbox Series RDNA2 guest, NVIDIA dGPU host; currently about 80 ms per frame spent on write-watch, hash, detile and upload, with about 89% of flushes copying nothing).

Date of research: 2026-11-27. Most code citations are to current `main`/`master` source fetched on that date. PR merge dates are from the GitHub API.

---

## 1. Write-tracking granularity and mechanisms

### Takeaway
Every modern high-performance emulator here uses **4 KiB page-protection faults** (VirtualProtect or mprotect plus an exception/signal handler; userfaultfd write-protect on Linux in shadPS4). Page state lives in **64-pages-per-u64 bitmaps** inside fixed-size regions (shadPS4: 16 MiB regions; yuzu: one word per 256 KiB). Protection changes are **batched into contiguous runs** and **refcounted per page** ("watchers"). Nobody in this set uses GetWriteWatch. The cheapest designs short-circuit with summary bits and lock-free "no effect" checks before touching locks or the OS.

### Cited Findings
**shadPS4 (closest analogue: an AMD GCN guest with unified memory)**
- PageManager keeps per-4 KiB page state with `u8 num_write_watchers` and `u8 num_read_watchers`. A page is write-protected while it has at least one write watcher and read-protected while it has at least one read watcher. Several caches (buffer and texture) can watch the same page; the cap is 255 watchers. — [page_manager.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/page_manager.cpp)
- Backends:
  - Linux: a **userfaultfd** implementation (`UFFDIO_REGISTER_MODE_WP`, `UFFDIO_WRITEPROTECT`, a dedicated handler thread), with a fallback to a signal handler.
  - Windows and others: a `SignalImpl` that registers a top-priority access-violation handler. Its `GuestFaultSignalHandler` calls `rasterizer->InvalidateMemory(addr, size)` on write faults and `ReadMemory` on read faults.
  - Source: [page_manager.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/page_manager.cpp)
- The `UpdatePageWatchers` loop coalesces consecutive pages whose new permission is the same into one `Protect()` call ("release_pending"). This minimises VirtualProtect/mprotect syscalls. — [page_manager.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/page_manager.cpp)
- Region bitmap layout:
  - `BYTES_PER_PAGE = 4_KB`, `PAGES_PER_WORD = 64`, `HIGHER_PAGE_BITS = 24`, which gives **16 MiB RegionManager regions**.
  - `RegionBits` is a 64-byte-aligned `std::array<u64, NUM_REGION_WORDS>` plus `set_summary` and `clear_summary` words for fast "anything set?" checks.
  - Each region holds separate CPU-dirty and GPU-dirty bitsets. Initial state is `cpu.Fill(true)` (everything needs upload) and `gpu.Fill(false)`.
  - Sources: [region_definitions.h](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/buffer_cache/region_definitions.h), [region_manager.h](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/buffer_cache/region_manager.h)
- `ChangeRegionState` first calls `HasEffect<cpu_op,gpu_op>(bounds)` and returns early if no bit would change. It then batches protection updates for the whole region via `UpdatePageWatchersForRegion`. Range iteration uses `countr_zero`/`countr_one` on 64-bit words. — [region_manager.h](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/buffer_cache/region_manager.h)
- History of the tracker:
  - **PR #3070** (merged 2025-06-20), "Page manager/region manager optimization", added an AVX-accelerated bit array and batched mprotects per region. Its stated motivation: DMA-heavy games are slow "mainly because the amount of memory protections and synced buffers". — [PR #3070](https://github.com/shadps4-emu/shadPS4/pull/3070)
  - **PR #3798** (closed, not merged) moved to per-page locks using a lock bitmask in each word: "acquiring a lock is a bitwise or and a cmpxchg instruction", up to 64 pages at once, with waitable atomics under contention. — [PR #3798](https://github.com/shadps4-emu/shadPS4/pull/3798)
  - **PR #5100** (merged 2026-09-25) removed the separate read/write bitsets ("arent actually needed") and made all functions operate only on the input word range. It also supports **fused read+write protection changes** and raised region size to **16 MiB "to allow batching more protection operations."** — [PR #5100](https://github.com/shadps4-emu/shadPS4/pull/5100)
  - **PR #5277** (merged 2026-10-05) added a **lock-free bypass when no state update is needed**: "The lock takes a non insignificant part of CPU time". State bits are now written strictly after the page-manager protection update, so a lock-free reader never sees uncommitted state. — [PR #5277](https://github.com/shadps4-emu/shadPS4/pull/5277)
  - **PR #4212** (merged 2026-04-05): a guest `mprotect` can clobber the tracker's protection, so the cache must invalidate and re-track on guest protection changes. This fixed Crash Team Racing. — [PR #4212](https://github.com/shadps4-emu/shadPS4/pull/4212)
  - Open PR #5779 "Drop page watchers when memory is mapped" (title only seen). — [search listing](https://github.com/shadps4-emu/shadPS4/pulls?q=buffer+cache)

**yuzu / Eden (Switch)**
- `WordManager` in yuzu (2022) and its Eden descendant (2026) uses `PAGES_PER_WORD = 64` and `BYTES_PER_PAGE = DEVICE_PAGESIZE` (4 KiB). It keeps separate bit arrays for five types:
  - `CPU`
  - `GPU`
  - `CachedCPU`: CPU writes deferred while the region is GPU-owned.
  - `Untracked`: pages currently unprotected.
  - `Preflushable`: GPU-written data that may be downloaded ahead of time.
  - Source: [Eden word_manager.h](https://git.eden-emu.dev/eden-emu/eden/src/branch/master/src/video_core/buffer_cache/word_manager.h), [memory_tracker_base.h](https://git.eden-emu.dev/eden-emu/eden/src/branch/master/src/video_core/buffer_cache/memory_tracker_base.h)
- yuzu's 2021 Buffer Cache Rewrite (BCR):
  - buffers are aligned to 4 KiB pages
  - modifications are tracked per page in bit arrays using C++20 `countr_zero`/`countr_one`
  - a flat array "32 MiB wide" maps CPU pages to buffers
  - example: modifying 1 byte of a 524,288-byte buffer uploads only the 4,096-byte page that contains it
  - Source: [yuzu BCR blog (mirror)](https://yuzu-mirror.github.io/entry/yuzu-bcr)

**Ryujinx (Switch; upstream repo DMCA'd, only mirrors remain)**
- Tracking uses "region handles" (PR #1272, "Memory Read/Write Tracking using Region Handles", by riperiperi). Its commit notes "Greatly improves performance for nvdec videos (with range tracking)". — [mirror commit graph](https://bytes.keithhacks.cyou/etc/ryujinx-mirror/commits/commit/c881cd2d1452dc6ad87a570db76139a0c6105132/Ryujinx.Memory/Tracking)
- `MultiRegionHandle` / `BeginGranularTracking` takes a granularity parameter and can inherit state from existing handles. PR #2330 made buffer handles inherit state on resize instead of being recreated. — [MemoryTracking.cs mirror](https://bytes.keithhacks.cyou/etc/ryujinx-mirror/src/commit/54adc5f9fb65f4b03bc28da5899d2413a84f66c2/Ryujinx.Memory/Tracking/MemoryTracking.cs)
- PR #2286 ("POWER") added a **"volatile" region handle mode**: handles that are written constantly stop being re-protected. — [mirror commit graph](https://bytes.keithhacks.cyou/etc/ryujinx-mirror/commits/commit/c881cd2d1452dc6ad87a570db76139a0c6105132/Ryujinx.Memory/Tracking)

**Xenia (Xbox 360)**
- `SharedMemory` mirrors the whole 512 MiB physical space (`kBufferSizeLog2 = 29`) at system-page granularity. Per 64 pages it keeps a block `{u64 valid; u64 valid_and_gpu_written;}`, interleaved "so bit scan can be used to quickly extract ranges". — [shared_memory.h](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.h)
- Watches (used by the texture cache) are bucketed into 4 MiB buckets (`kWatchBucketSizeLog2 = 22`) and pool-allocated, so a write fault finds affected textures quickly. — [shared_memory.h](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.h)
- **Invalidation widening** (measured): on a non-exact write fault, Xenia invalidates up to 256 KiB around the faulting page, stopping at GPU-written pages. The code comment says: "It's a lot cheaper to upload some excess data than to catch access violations". With 4 KB callbacks, title 58410824 (a software-rendered game) "runs at 4 FPS on Intel Core i7-3770". With 64 KB, the CPU game code takes 3 ms per frame; with 256 KB it takes 0.7 ms. — [shared_memory.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.cc)
- `UploadRanges` must call `MakeRangeValid` (which re-protects) **before** the memcpy, so a write that races the copy is not lost. — [shared_memory.h](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.h)

**RPCS3 (PS3)**
- The texture cache relies on guest memory protection with two lock kinds. Under a **read-only lock**, Cell threads keep reading normally. Under a **no-access lock**, the texture cache is notified. The September 2018 report notes the race: once no-access is removed, other threads can read stale data. — [RPCS3 Progress Report Sept 2018](https://rpcs3.net/blog/?p=1495)

**Cemu (Wii U)**: tracking without page protection
- The buffer cache uses 1 KiB cache pages (`CACHE_PAGE_SIZE 0x400`) with a **per-page 64-bit hash**. There is no OS page protection for buffers.
- Invalidation hints come from the **guest's own cache-maintenance calls**. `LatteBufferCache_notifyDCFlush(address,size)` sets bits in a sparse bitset under a spinlock; `processDCFlushQueue` swaps double-buffered bitsets and invalidates those pages.
- Each range keeps only one coarse continuous invalidation interval (to keep the hot path cheap). Pages inside it are re-hashed, and only pages whose hash changed are uploaded.
- Source: [LatteBufferCache.cpp](https://github.com/cemu-project/Cemu/blob/main/src/Cafe/HW/Latte/Core/LatteBufferCache.cpp)

### Inferences
- VIctory's Windows write watch / guard pages are in the same family as these designs. The difference is that leading emulators (a) refcount watchers per page so several consumers share one protection state, (b) coalesce protection syscalls into runs, and (c) never scan or hash a page whose dirty bit is clear. GetWriteWatch, by contrast, makes the host *query* the full watched range every frame: the cost is O(watched pages) even when nothing changed. Fault-driven tracking costs O(pages written), plus the cost of each fault.
- Xenia's measurement (4 KiB faults: 4 FPS; 256 KiB granularity: 0.7 ms) shows fault count matters more than over-uploading. For streaming regions that the guest rewrites every frame, faulting on every page each frame is the worst case. Ryujinx's "volatile" mode and shadPS4's stream path (section 3) are the escape hatches.
- An Xbox Series title uses Microsoft's own GPU-visible memory APIs. A Cemu-style hint (hooking guest cache-flush, `WriteCombine`, or GPU-mapping API calls to mark dirty ranges) may be available in VIctory's HLE layer and could replace page faults for known streaming allocations. This is inference; VIctory's guest API surface was not examined here.

### Gaps
- I found no emulator in this set that uses `GetWriteWatch`/`MEM_WRITE_WATCH` for GPU coherency, and no published comparison of GetWriteWatch against guard-page cost.
- Linux soft-dirty bits are not used by any of these (shadPS4 uses userfaultfd WP only).
- Ryujinx primary source (PR text, current code) is unreachable: the GitHub repo is DMCA-blocked (HTTP 451), and Ryubing's GitLab raw paths returned "Not found". Ryujinx details come only from mirror commit logs.

---

## 2. Cache-invalidation strategy: hash vs trust protection, partial hashing, deferred flushing, GPU-modified tracking

### Takeaway
The fast emulators **trust page protection** for "did the CPU write?" and only hash in narrow cases:
- shadPS4 hashes **only the first 8x8 texels** of sub-page images whose page faulted.
- Dolphin hashes with **sampling**.
- Cemu hashes per 1 KiB page, but only inside invalidated ranges.

All of them keep a **GPU-modified bit per page**. A GPU-written page is never re-uploaded from stale CPU memory, and is read back only when the CPU actually reads it.

### Cited Findings
**shadPS4 texture cache**
- On a write fault, `TextureCache::InvalidateMemory` checks each overlapping image:
  - If the write overlaps the image, it marks the image `CpuDirty` and untracks it entirely, so further guest writes run at full speed until the next use re-protects it.
  - If the faulting page only partially covers the image, it untracks just the head or tail page, without marking dirty ("If it really was modified it will receive more invalidations on its other pages").
  - If the image lies entirely within one page, it marks it `MaybeCpuDirty` and stores an XXH3 hash.
  - Source: [texture_cache.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/texture_cache/texture_cache.cpp)
- For `MaybeCpuDirty`, shadPS4 re-hashes **only the first up-to-8x8 pixels** (`"For now we'll just check up to 64 first pixels"`). If the hash matches, the re-upload is skipped. — [texture_cache.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/texture_cache/texture_cache.cpp)
- Images written by the GPU (compute or storage writes to memory) get `GpuDirty` via `InvalidateMemoryFromGPU`. PR #5599 (merged 2026-11-01) extended this to images stored contiguously after the written one (YUV planes). — [PR #5599](https://github.com/shadps4-emu/shadPS4/pull/5599)
- Demand-driven readback: open PR #5434 adds **read watchers**, which read-protect pages of GPU-modified colour images. The image is downloaded (and re-tiled) only when the CPU actually reads a guarded page. It replaces `readbackLinearImages`, which "imposed synchronous readbacks on every frame". Guards are disarmed after readback and re-armed after the next GPU write. A page is dropped from read guarding after 3 faults that turn out to be non-image data. — [PR #5434](https://github.com/shadps4-emu/shadPS4/pull/5434)

**shadPS4 buffer cache**
- The CPU and GPU bitsets per region support `IsRegionCpuModified` and `IsRegionGpuModified`. A read-only buffer is not streamed if the region is GPU-modified, so newer GPU data is never overwritten. — [buffer_cache.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/buffer_cache/buffer_cache.cpp)
- **Batched uploads (PR #5100, merged 2026-09-25)**: "Requested ranges are gathered into an interval set and flushed before any label write/interrupt or before queue submits." Copies go into an on-demand "upload" command buffer that is submitted before the primary one. Several (upload, primary) pairs are batched into a single queue submit "to avoid overhead of excessive submissions." — [PR #5100](https://github.com/shadps4-emu/shadPS4/pull/5100)
- **DMA fault buffer**: shaders that access guest memory through raw pointers (DMA / buffer device address) mark the touched pages in a GPU-side **fault bitmap** (atomic ops since PR #3263; one bit per sparse page, `fault_buffer_size = sparse_num_pages/8`). A compute shader parses the bitmap into up to 1,024 fault entries, which are downloaded and used to create or sync those buffers for the next use. The GPU tells the CPU which memory it touched. — [fault_manager.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/buffer_cache/fault_manager.cpp), [PR #3263](https://github.com/shadps4-emu/shadPS4/pull/3263), [PR #3809](https://github.com/shadps4-emu/shadPS4/pull/3809)
- **Sparse arenas (PR #5047, merged 2026-09-22)**: the old 16 KiB-page "join overlap" scheme could make a large VRAM spike, e.g. a 1 GB+ buffer plus a partially overlapping range gets fully reallocated, which can OOM lower-VRAM GPUs. It was replaced by 4 GiB VA arenas of sparse-residency blocks made resident on demand, with residency requests batched per submit. — [PR #5047](https://github.com/shadps4-emu/shadPS4/pull/5047)
- Open PR #5727 releases sparse residency on unmap: Black Ops III ran out of device memory before the title screen on an 8 GB card without it. — [PR #5727](https://github.com/shadps4-emu/shadPS4/pull/5727)

**Xenia**
- `valid_and_gpu_written` marks pages that hold resolve (render-to-memory) output. Such pages are "valid" and are not re-copied from main memory until the CPU writes them. Invalidation widening deliberately stops at GPU-written pages. — [shared_memory.h](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.h), [shared_memory.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.cc)

**yuzu / Eden**
- Before marking a range CPU-modified, `MarkRegionAsCpuModified` checks whether the range is GPU-modified. CPU writes to GPU-owned regions go to the `CachedCPU` bitmap and are applied later (`FlushCachedWrites`), not immediately invalidating GPU data. `Preflushable` marks GPU data that can be downloaded ahead of time. — [Eden buffer_cache.h](https://git.eden-emu.dev/eden-emu/eden/src/branch/master/src/video_core/buffer_cache/buffer_cache.h), [memory_tracker_base.h](https://git.eden-emu.dev/eden-emu/eden/src/branch/master/src/video_core/buffer_cache/memory_tracker_base.h)
- Reported speedups:
  - BCR (2021), from the blog: up to 84% (RTX 3070, OpenGL), up to 55% (RX 550, Vulkan), and up to 223% (Vega iGPU, *Paper Mario: The Origami King*). — [yuzu BCR blog (mirror)](https://yuzu-mirror.github.io/entry/yuzu-bcr)
  - Same release, from press: an 89% average on a Ryzen 5 3400G. — [TechPowerUp](https://www.techpowerup.com/278360/nintendo-switch-yuzu-emulator-receives-significant-performance-improvements-in-first-2021-update)
  - A 2023 rework of the old buffer cache code: up to 87%, about 50% average (press coverage of the April 2023 progress report; the primary report was not retrieved). — [WCCFtech](https://wccftech.com/lastest-yuzu-switch-emulator-builds-significantly-boost-performance//amp/)

**Ryujinx**
- PR #2971 discussion notes that texture flush via memory tracking was originally added when "our CPU and various other components were considerably slower", and that old texture data could be flushed over newer data. — [Ryujinx PR #2971](https://github.com/Ryujinx/Ryujinx/pull/2971) (via search snippet; the upstream repo is now blocked)

**Dolphin (GC/Wii)**: hashing instead of protection
- The texture cache hashes texture data (`Common::GetHash64`) on lookup to detect changes. `iSafeTextureCache_ColorSamples` controls **sampled hashing**: `samples == 0` hashes the whole texture, otherwise it hashes every (len/8/samples)-th u64. TLUT/palette data is hashed separately and XORed in. — [TextureCacheBase.cpp](https://github.com/dolphin-emu/dolphin/blob/master/Source/Core/VideoCommon/TextureCacheBase.cpp), [Hash.cpp](https://github.com/dolphin-emu/dolphin/blob/master/Source/Core/Common/Hash.cpp)

**Cemu**
- Per-1 KiB-page hashes are re-checked only inside DCFlush-invalidated ranges. Changed pages are uploaded in contiguous runs (`uploadPages(begin,end)`).
- Pages written by GPU streamout get **signature filler bytes**. Their hashes are updated incrementally, so the GPU's own writes do not trigger a CPU re-upload. A fully replaced page uses a precomputed constant hash (`c_fullStreamoutPageHash`).
- Source: [LatteBufferCache.cpp](https://github.com/cemu-project/Cemu/blob/main/src/Cafe/HW/Latte/Core/LatteBufferCache.cpp)

### Inferences
- VIctory's "8,673 of 9,770 flushes copy nothing" is exactly what the summary-bit and `HasEffect` early-outs (shadPS4 `RegionBits::set_summary`, PR #5277's lock-free bypass) and yuzu's word-level bit scans are built to make nearly free. A no-op refresh check should cost a few word loads, not a read+hash of the resource.
- shadPS4 hashes only when page protection is ambiguous (several small images share a page), and then only 64 texels. Full blake3 over every candidate each frame is far outside common practice. Hashing as a second-level filter after a dirty bit is reasonable. Hashing as the primary detector is the Dolphin model, which exists because GC/Wii has no MMU-protectable texture memory abstraction in the emulator.
- The GPU-modified bit is the key to "avoid re-uploading render targets written by the GPU". Pages written by GPU (render targets, UAV writes, copies to guest memory) should be flagged GPU-owned. They should not be re-uploaded on later checks, and should be read back only on a CPU read fault (shadPS4 PR #5434) or an explicit guest sync point.
- Batching uploads into one interval set and one copy command list per submit (shadPS4 PR #5100) maps directly to D3D12: one upload heap ring plus one `CopyBufferRegion` list executed ahead of the main list.

### Gaps
- shadPS4 PR #5100 and #5277 give no fps or ms numbers in their descriptions.
- A fork PR (georgemoralis/shadPS4 #58) is described in search snippets as giving an FPS gain in inFamous Second Son by skipping a lock when no bit is set. I did not verify it from the primary PR.
- No source quantified hash cost against fault cost directly, except Xenia's fault-granularity numbers.

---

## 3. Rarely-written textures vs streamed buffers (constant/vertex ring buffers)

### Takeaway
Small, frequently rewritten read-only data is **not cached at all**. It is copied straight from guest memory into a host **stream/ring buffer** at bind time, which avoids protection faults and cache bookkeeping. shadPS4's threshold is 16 KiB; yuzu adapts between 4 and 16 KiB using a hit-rate heuristic. Large or rarely written data goes through the tracked cache. Textures are uploaded as raw guest bytes and detiled on the GPU (Xenia).

### Cited Findings
- **shadPS4**:
  - `STREAM_THRESHOLD = 16_KB` and a 128 MB stream buffer.
  - In `ObtainBuffer`, a read-only, size ≤ 16 KiB, not-GPU-modified buffer is memcpy'd from guest memory into the device-local stream buffer: "For read-only buffers use device local stream buffer to reduce renderpass breaks."
  - Sources: [buffer_cache.cpp](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/buffer_cache/buffer_cache.cpp), [buffer_cache.h](https://github.com/shadps4-emu/shadPS4/blob/main/src/video_core/buffer_cache/buffer_cache.h)
- shadPS4 open PR #5575 notes the cost of that rule: "every small read only buffer a draw uses ... is copied into the stream buffer on every draw, even when its contents haven't changed". It proposes uploading once into the main buffer and binding it directly until the CPU rewrites it, then reverting that address to per-draw streaming (motivated by The Last Guardian). — [PR #5575](https://github.com/shadps4-emu/shadPS4/pull/5575)
- shadPS4 open PR #5467: streaming must be skipped when the read aliases a GPU-written image, or stale guest data is read (P.T. mip generation). — [PR #5467](https://github.com/shadps4-emu/shadPS4/pull/5467)
- **yuzu / Eden uniform buffers**:
  - Each frame, cache "hits" (`SynchronizeBuffer` found nothing to upload) and "shots" are accumulated over a sliding window. If `hits*256 < shots*251` (hit rate below ~98%), `uniform_buffer_skip_cache_size = DEFAULT_SKIP_CACHE_SIZE` (4 KiB). Otherwise it is 0 and the tracked cache is used.
  - Uniform data ≤ 16 KiB (`MAX_STREAMED_UNIFORM_BYTES`) that is already CPU-modified is streamed, "which ends the current render pass" otherwise.
  - GPU-modified ranges are never streamed.
  - Source: [Eden buffer_cache.h](https://git.eden-emu.dev/eden-emu/eden/src/branch/master/src/video_core/buffer_cache/buffer_cache.h), [buffer_cache_base.h](https://git.eden-emu.dev/eden-emu/eden/src/branch/master/src/video_core/buffer_cache/buffer_cache_base.h)
- yuzu BCR history: the stream buffer inherited from Citra was kept for small uploads on AMD/Intel/Mesa OpenGL. On NVIDIA OpenGL, immediate uploads with fast caching beat the stream buffer for large resources. — [yuzu BCR blog (mirror)](https://yuzu-mirror.github.io/entry/yuzu-bcr)
- **Ryujinx**'s "volatile" handle mode (PR #2286) stops re-protecting handles that are dirtied constantly. — [mirror commit graph](https://bytes.keithhacks.cyou/etc/ryujinx-mirror/commits/commit/c881cd2d1452dc6ad87a570db76139a0c6105132/Ryujinx.Memory/Tracking)
- **Xenia** keeps one GPU-side copy of guest physical memory: a 512 MiB buffer, sparse via D3D12 tiled resources with 4 MiB tile allocations and `UpdateTileMappings`. Dirty page ranges are uploaded via an upload-buffer pool and `CopyBufferRegion`. Vertex and index fetches read straight from this buffer. Textures are converted by **load compute shaders** (`kLoadShaderIndex*`) that read untiled-or-tiled guest bytes from the shared-memory buffer. Detiling and format conversion are on the GPU; the CPU only copies raw changed pages. — [d3d12_shared_memory.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/d3d12/d3d12_shared_memory.cc), [d3d12_texture_cache.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/d3d12/d3d12_texture_cache.cc), [shared_memory.h](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.h)
- **Cemu** handles GPU streamout regions separately: finer-grain uploads filtered by signature, as noted in section 2. — [LatteBufferCache.cpp](https://github.com/cemu-project/Cemu/blob/main/src/Cafe/HW/Latte/Core/LatteBufferCache.cpp)

### Inferences
- For VIctory: constant buffers and dynamic vertex/index rings under ~16 KiB per bind should be memcpy'd into a D3D12 upload ring (or a device-local ring via a copy) at bind time, with no write tracking and no hashing. Faulting on these pages every frame is pure overhead. A yuzu-style hit-rate heuristic can decide this per call site.
- Xenia's design (one raw mirror buffer of guest memory, page-granular upload of dirty runs, GPU-side detiling) moves detile cost off the 12400F. The RDNA2 swizzle modes would need compute detilers, the same way Xenia handles Xenos tiling.

### Gaps
- No source reports a measured cost split between stream and cache paths in shadPS4. PR #5575 has a profiling claim but no numbers.

---

## 4. Host-mapped guest memory (zero-copy: VK_EXT_external_memory_host, imported host pointers)

### Takeaway
Several emulators import guest memory as GPU-visible host memory:
- RPCS3: "passthrough DMA", used for transfers.
- Vita3K: an "External Host" mapping method, alongside double-buffer and page-table methods.
- Azahar: imports host pointers in its Vulkan renderer.

It works on NVIDIA, with caveats. On NVIDIA/Windows an import range must lie inside one VirtualAlloc region. Imports are usually used as a **copy source/target or for small data**, not for sampling large textures over PCIe. shadPS4 and Xenia do not use it for their main caches.

### Cited Findings
- **RPCS3**:
  - `supports_passthrough_dma = get_external_memory_host_support()`.
  - With it, `create_dma_block` creates `dma_block_EXT` objects: a `vk::buffer` built from `vm::get_super_ptr(base_address)`, i.e. imported guest memory. They are used as `TRANSFER_SRC | TRANSFER_DST`, and `flush`/`load` become NOPs. DMA blocks are 64 KiB aligned (`s_dma_block_length = 0x10000`).
  - NVIDIA-on-Windows pitfall: before importing, RPCS3 calls `VirtualQuery` and allows the import only if `RegionSize >= length`. Otherwise it falls back to a copying `dma_block`. The comment adds "*nix behavior is unknown with NVIDIA drivers".
  - Source: [VKDMA.cpp](https://github.com/RPCS3/rpcs3/blob/master/rpcs3/Emu/RSX/VK/VKDMA.cpp), [VKGSRender.cpp](https://github.com/RPCS3/rpcs3/blob/master/rpcs3/Emu/RSX/VK/VKGSRender.cpp), [memory.cpp](https://github.com/RPCS3/rpcs3/blob/master/rpcs3/Emu/RSX/VK/vkutils/memory.cpp)
- **Vita3K**: a user-selectable `memory_mapping` setting with methods `Disabled`, `DoubleBuffer`, `PageTable`, `ExternalHost` and (Android) `NativeBuffer`.
  - Memory mapping requires buffer-device-address support and is disabled on MoltenVK.
  - `ExternalHost` requires `VK_EXT_external_memory_host` and is disabled when `minImportedHostPointerAlignment > 4096` ("should only concern a few intel iGPUs").
  - Source: [Vita3K renderer.cpp](https://github.com/Vita3K/Vita3K/blob/master/vita3k/renderer/src/vulkan/renderer.cpp)
- **Azahar (3DS)** imports host pointers via `vk::ImportMemoryHostPointerInfoEXT` in `renderer_vulkan.cpp`. I did not confirm its purpose; it is likely screenshot or framebuffer download. — [Azahar renderer_vulkan.cpp](https://github.com/azahar-emu/azahar/blob/master/src/video_core/renderer_vulkan/renderer_vulkan.cpp)
- Code search found no `ImportMemoryHostPointerInfoEXT` in shadPS4, Dolphin, xenia-canary or PCSX2. A plain search for "ExternalMemoryHost" in shadPS4 hit only settings and memory files. shadPS4 instead uses a **device-local sparse mirror plus BDA page table** (PR #5047, #5233). — [PR #5047](https://github.com/shadps4-emu/shadPS4/pull/5047), [PR #5233](https://github.com/shadps4-emu/shadPS4/pull/5233)
- Driver pitfalls reported outside emulators:
  - `ErrorOutOfDeviceMemory` when allocating with the extension on NVIDIA. — [NVIDIA forum](https://forums.developer.nvidia.com/t/allocating-memory-in-vulkan-api-with-vk-ext-external-memory-host-extension-outputs-erroroutofdevicememory/181605)
  - `ERROR_INVALID_EXTERNAL_HANDLE` on AMD in a wlroots MR. — [wlroots MR 3705](https://gitlab.freedesktop.org/wlroots/wlroots/-/merge_requests/3705)
  - The spec says compatible memory types are implementation-dependent. — [Khronos VK_EXT_external_memory_host](https://docs.vulkan.org/refpages/latest/refpages/source/VK_EXT_external_memory_host.html)
- **D3D12 equivalent**: `ID3D12Device3::OpenExistingHeapFromAddress` creates a heap over existing host memory (it must be a VirtualAlloc'd region). This is the analogue VIctory would use. — [Microsoft docs](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/nf-d3d12-id3d12device3-openexistingheapfromaddress)

### Inferences
- For a dGPU (RTX 4060 on PCIe 4.0 x8), GPU reads from imported system memory cross PCIe on every access. That is fine as a **copy source**: a `CopyBufferRegion` from the imported heap to VRAM replaces the CPU memcpy into an upload heap, saving one CPU copy of the 60–180 MB per frame. It is poor for repeatedly sampled textures. RPCS3 uses it this way (transfer src/dst only).
- This addresses the "CPU copies" part of VIctory's 80 ms without changing tracking. The dirty-range list would drive GPU-side copies from an imported view of guest memory. Constraints:
  - each import must fit inside one VirtualAlloc region (RPCS3's NVIDIA check)
  - the guest heap would need to be allocated in a compatible way
  - D3D12 ordering would need fences, so the guest does not write a range while a copy of it is in flight. This mirrors Xenia's "MakeRangeValid before memcpy" rule: re-protect before the GPU copy is issued.

### Gaps
- No emulator in this set published performance numbers for host-pointer import against staging copies.
- Vita3K's per-method performance and the reason it defaults to `DoubleBuffer` were not found.
- Whether RPCS3 also binds imported memory for shader reads was not verified; the code shows transfer usage only.

---

## 5. Concrete performance numbers found (summary)
- **Xenia**, fault granularity: 4 KiB invalidation gives 4 FPS; 64 KiB gives 3 ms per frame of CPU game code; 256 KiB gives 0.7 ms (title 58410824, i7-3770). — [shared_memory.cc](https://github.com/xenia-project/xenia/blob/master/src/xenia/gpu/shared_memory.cc)
- **yuzu BCR (2021)**: up to +84% (RTX 3070 OpenGL), +55% (RX 550 Vulkan), +223% (Vega iGPU, Paper Mario TOK). — [yuzu BCR blog](https://yuzu-mirror.github.io/entry/yuzu-bcr). Press reported an 89% average on a Ryzen 5 3400G. — [TechPowerUp](https://www.techpowerup.com/278360/nintendo-switch-yuzu-emulator-receives-significant-performance-improvements-in-first-2021-update)
- **yuzu 2023 buffer cache rework**: up to +87%, about +50% average (press, secondary). — [WCCFtech](https://wccftech.com/lastest-yuzu-switch-emulator-builds-significantly-boost-performance//amp/)
- **Ryujinx region handles** (#1272): "Greatly improves performance for nvdec videos" (qualitative). — [mirror](https://bytes.keithhacks.cyou/etc/ryujinx-mirror/commits/commit/c881cd2d1452dc6ad87a570db76139a0c6105132/Ryujinx.Memory/Tracking)
- **shadPS4** #3070, #5100 and #5277: no numbers in the PR text; the qualitative motivation is the cost of protections, syncs, submits and locks.

### Inferences (prioritised for VIctory, derived from the above)
1. **Cheapen no-op checks**: per-16 MiB region summary bits plus lock-free early-out (shadPS4 #5277). This targets the 89% of flushes that copy nothing.
2. **Stop tracking small streamed buffers**: copy ≤16 KiB read-only binds into a ring every draw (shadPS4, yuzu), or use a hit-rate heuristic (yuzu). Treat always-dirty ranges as "volatile" (Ryujinx).
3. **Reduce fault count** by widening invalidation to 64–256 KiB runs bounded by GPU-written pages (Xenia), and batch protection changes (shadPS4 #3070, #5100).
4. **GPU-owned bit**: never re-upload GPU-written pages; read back lazily on a CPU read fault (shadPS4 #5434; Xenia `valid_and_gpu_written`; yuzu `CachedCPU`/`Preflushable`).
5. **Hash only as a tie-breaker** (shadPS4: 64 texels, sub-page images), not as the primary detector.
6. **Move detiling to GPU compute** over a raw mirror buffer (Xenia), and batch all uploads into one pre-submit copy list (shadPS4 #5100).
7. **Optionally**, use `OpenExistingHeapFromAddress` so the GPU copies dirty ranges straight from guest memory (RPCS3-style passthrough), eliminating the CPU staging memcpy.

### Gaps (cross-cutting)
- Citra/Azahar and PCSX2 internals were not examined in source in this pass. Citra's rasterizer cache is generally known to mark cached pages via the memory system's page-type table (slow-path writes) rather than OS protection, and PCSX2's GS sees writes only through GIF transfers into emulated GS VRAM. Neither claim is verified from primary sources here.
- Dolphin's default sample count for "Fast" texture cache accuracy (believed to be 128, with Safe = 0) is not confirmed from source in this pass.
- No shadPS4 measurement quantifies the userfaultfd vs signal-handler difference.
