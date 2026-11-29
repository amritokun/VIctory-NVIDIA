# Running an Xbox Series title on an RTX 4070: technical findings, end to end

These findings come from two days of profiling VIctory-NVIDIA running an Xbox Series title natively on a Windows PC with D3D12. Sources: GPU traces with hardware counters, per-pass GPU timestamps, per-pipeline timing, CPU stage sampling, memory and barrier censuses, and targeted microbenchmarks. Numbers are measured values from that work unless marked as a **hypothesis**.

---

## 1. Test machine and profile

| Item | Value |
| --- | --- |
| CPU | Ryzen 7 5700X (8 cores, no integrated graphics) |
| RAM | 32 GB (suspected instability, see section 9) |
| GPU | RTX 4070 12 GB. Clock steady at 2745 MHz, 54–57 °C, 70–95 W of a 215 W limit |
| Motherboard | B450 chipset |
| PCIe link | **Gen 3 x8** (~7.9 GB/s). The card supports Gen 4 x16 and the platform Gen 3, so Gen 3 is expected, but **x8 is not**: with this CPU the main slot should negotiate x16 |
| Resizable BAR | Off at first (BAR1 = 256 MiB), later enabled (BAR1 = 16 GiB) |
| Emulated profile | Series S, internal 1080p, output 1440p, DLSS performance, frame generation off |
| Goal | 30 fps (~33 ms per frame) in a heavy open-world scene (~6,000 draws per frame) |

---

## 2. Outcome

| State | Heavy scene, on foot |
| --- | --- |
| Starting point | 15–16 fps (63–67 ms per frame) |
| After the CPU and helper-work optimizations that held up (sections 4 and 5.6) | **17–19 fps** (53–58 ms) |
| While driving, or in dense areas | 8–11 fps (GPU "slow mode"; section 6) |
| With the per-page coherence model as implemented | 6–9 fps (regression; section 7) |

30 fps was not reached. The reasons follow.

---

## 3. Core diagnosis: two ceilings of almost the same height

In the heavy scene, with the GPU behaving normally:

| Side | Cost per frame |
| --- | ---: |
| **CPU**, submitting thread (preparing each submission) | 45–56 ms |
| **GPU**, 85–89% busy | ~48 ms |
| Title draws on the GPU | ~22 ms |
| Title compute on the GPU | ~19 ms |
| VIctory's helper GPU work | 8.6–12 ms |

- When the CPU limits, the GPU sits idle 5–7 ms per frame waiting for the next submission, while the CPU waits for the GPU only 0.1–0.2 ms.
- **Cutting only the CPU moves the wait to the GPU.** An experiment that skipped most CPU-side checks proved it: the time saved became time spent waiting on the GPU, and FPS did not move. Even with the CPU at 35 ms, the GPU holds the frame at ~48 ms (~20–21 fps).
- **The title's own ceiling:** its translated draws and compute take ~41 ms. Even at zero emulator overhead that caps the scene at **~24 fps**. Reaching 30 fps also means cutting into the title's translated GPU work.
- **Misleading metric:** a counter labelled "on the GPU" was in fact the **CPU waiting for the GPU**, not GPU execution time. Reading it as GPU time led to the wrong conclusion early on.

---

## 4. CPU: where the time goes

### 4.1 Breakdown of the submitting thread

| Step | Start | After optimizations |
| --- | ---: | ---: |
| **Total preparation per frame** | ~50–55 ms | **39–50 ms** |
| Shadow-buffer refreshes | ~17.5 ms | 14–19 ms |
| Refreshes per frame / share that **copy nothing** | ~10,000 / ~89% | 9,000–11,000 / 85–89% |
| Merging title bytes under in-flight GPU writes | 13.4 ms | **2.7–4.9 ms** |
| Copies within GPU memory | ~8.4 ms | 6.4–7.8 ms |
| Write-watch queries (`GetWriteWatch`) | ~4.4 ms | ~4.6 ms |
| Checks proven clean without a refresh | ~14% | **~36–43%** |
| Write-watch kernel calls per frame | ~422 | **~246** |

### 4.2 Root cause

The console has **unified memory**: CPU and GPU see the same bytes. A discrete GPU does not, so VIctory keeps **two copies** of the title's buffers: the guest memory in system RAM, and host "shadow" resources in VRAM (or in a CPU-visible heap in system RAM). Every frame it reconciles them: refreshes, compares, hashes, prefetches, merges under in-flight writes, and uploads through a staging ring.

**About 90% of refreshes check a range and copy nothing.** Most of the CPU cost is spent proving that nothing changed.

### 4.3 What worked on the CPU side

- **Per-generation clean checks:** skip a range's refresh when its generation proves nothing changed. Clean checks rose from ~14% to ~40%. Remaining fallbacks, by reason: a GPU writer on the range (~2,400/frame), an alias of the same physical memory (~1,600), a remap (~900), a cold resource (~800), a changed generation (~500).
- **Batched write-watch:** kernel calls fell from ~422 to ~246 per frame. Collection has to stay **per submission**, because the title writes memory between submissions without any signal.
- **Overlap filtering for the merge under in-flight writes:** the merge step fell from 13.4 ms to 2.7–4.9 ms. No candidate span was fully disjoint from a writer, so the gain came from the cheaper exact checks, not from skipping spans.

---

## 5. GPU: where the time goes

### 5.1 Per-pipeline timing (full coverage of ~45 frames)

About 47 ms were attributed to pipelines, out of a ~66 ms frame.

| Category | ms/frame |
| --- | ---: |
| Title mesh-shader passes (~200 pipelines, nearly all driven by ExecuteIndirect) | ~19.8 |
| Compute with emulated wave64 | ~8.6 |
| VIctory helper work | ~6.3 |
| Unrestricted compute | ~5.4 |
| Vertex/pixel graphics | ~5.4 |
| Native wave32 compute | ~1.5 |
| No pipeline bound (copies, barriers, waits) | ~15–20 |

### 5.2 Hardware counters

- **Wait-For-Idle in ~45–50% of the frame, SM throughput ~8%.** That is the signature of short, dependent, low-occupancy passes, not of a shortage of compute.
- ~1,000–1,500 go-idle events and ~530 graphics↔compute subchannel switches per frame.
- Per-range metrics in the trace export overlap: they add up to 4–9× the frame. They are only usable as ratios.

### 5.3 The mesh passes (~20 ms)

- The top 6 pipelines are ~46% of the mesh cost; the top 25 are ~77%.
- **Not a wave64 problem:** the top 60 have no group barriers and no LDS; they only use `ReadLaneFirst`.
- The most expensive are heavy-geometry passes (mesh shaders of 7,000–15,000 DXIL lines) with a nearly empty pixel stage, typically depth or shadow. In the trace these ranges are ~90–100% Wait-For-Idle.
- **~86% of the mesh weight sits in pipelines classified as waiting.** The "mesh cost" is mostly **the GPU draining the work before it**, not the mesh shaders themselves. This reading is not certified: a capture splitting waiting from execution is still missing.
- 28 of the top 60 pixel shaders use `discard` (~9 ms): alpha testing, a real cost.
- If waiting dominates, the lever is to shorten the passes the mesh work depends on, not to optimize the mesh work.

### 5.4 The title's barriers and queues

- **~95% of the title's barriers are real dependencies** (all-shading to all-shading). Narrowing or skipping them gains nothing.
- **~90% of the GPU work sits on one of the title's queues**; the other four add up to ~5.6 ms. Running the title's queues in parallel gains nothing.
- Translating the full barrier semantics instead of the conservative mapping cost ~8 fps: the extra handoffs outweighed any narrowing.

### 5.5 ExecuteIndirect and pipeline switches (microbenchmark)

- 3,400 mesh ExecuteIndirect calls cost **~33 µs in total**. The per-call cost is negligible.
- **Each graphics↔compute switch costs at least ~4.4 µs**, even with empty shaders. A lone dispatch costs ~0.04 µs.

### 5.6 VIctory's helper GPU work

| Item | Start | After optimizations |
| --- | ---: | ---: |
| Helper work total | 12.1 ms | **8.6–9.8 ms** |
| Coherence-compare dispatches per frame | ~548 (70% of them a single group) | **96** (batched, ~3.8 jobs per dispatch) |
| Coherence-hash dispatches per frame | ~42 | **17** |
| Compare time | 2.06 ms | 1.14 ms |
| Readback prefetch (~12 MB/frame) | 3.05 ms | **1.99 ms** (barrier narrowed to the flag buffer) |
| **Staging-ring upload copies** | 4.8–5.5 ms | **unchanged, now the largest item** |

- **Staging-ring uploads:** ~26–28 MB/frame copied from an **upload heap in system RAM, read by the GPU over the Gen 3 x8 link** (~4.7 GB/s effective). About 178 copy commands per frame are 64–256 KiB: the ring uploads **whole 64 KiB blocks**, not just what changed. The scatter, prologue and barriers around it cost ~0.1 ms.
- Moving the ring-to-staging copy onto a dedicated copy queue made **every** GPU pass ~2× slower (draws 22 → 53 ms). Reverting it restored normal speed.
- **Indirect-argument clamps:** a compute clamp runs before each batch of graphics ExecuteIndirect, which causes most graphics↔compute switches (clamp→mesh EI ~43/frame, clamp→draw EI ~18, mesh EI→clamp ~13). Hoisting the clamps earlier moved **none**: the clamp is recorded at the moment a graphics indirect opens the batch, so no pending graphics work exists to jump over. The remaining option is clamping everything at the start of the list, which needs proof that the producing submission has finished.

### 5.7 wave64 emulated on 32-wide warps

- Console compute is written for wave64 (RDNA). NVIDIA executes 32-thread warps. The translator splits one wave64 across two warps and emulates cross-lane operations (reductions, prefixes, ballots, lane reads) through LDS with group barriers.
- An audit of 227 emulated shaders found 137 with barriers or LDS added by the translation, but **212 of those barriers are necessary**: they stand in for wave64's implicit lockstep on LDS. The achievable gain is **~1–3 ms**, not the ~8.6 ms these shaders cost.
- The conservative optimizations (skip the emulation when no operation crosses the 32-lane half, treat uniform values locally, merge independent exchanges, deduplicate barriers) produced no measurable change on their own.
- **4 compute shaders fail to translate** ("no wave32 lowering for this wave64 program"), and their work is dropped. It is not proven whether these failures predate the optimizations. They are the first suspect if artifacts show up.

---

## 6. The GPU "slow mode" (open, and the biggest single cost)

**Symptom:** from one second to the next, **every** GPU pass becomes ~1.7–2× slower. The pass list and the draw count stay the same.

| | Normal | Slow |
| --- | ---: | ---: |
| Title draws | ~21–22 ms | 38–57 ms |
| Title compute | ~18–19 ms | 32–37 ms |
| VIctory helper work | ~9 ms | 14–23 ms |
| Staging uploads | ~5 ms | 7–9 ms |
| CPU waiting for the GPU | ~2 ms | 33–50 ms |

- FPS drops to 8–11. It happens **while driving** and in dense areas, and clears within seconds of stopping and leaving the car. It flips on and off as a state, not as a gradual ramp.
- **Ruled out** by sampling the GPU every second: clock (fixed at 2745 MHz), temperature (~55 °C), power limit, VRAM use (stable at 10.4 of 12 GB), another process on the GPU, frame generation.
- **Board power rises from ~75 to ~95 W**: the increase alone cannot distinguish queue contention from memory traffic.
- **Hypotheses:**
  1. heavy concurrent work on another queue (the title's async compute, or a VIctory queue), which a per-pass profiler on the main queue cannot see but which slows every pass on it;
  2. resources resident in **system RAM**. ~6 GB of the GPU's resources live in shared system memory, and local VRAM runs at **~98% of the OS budget**, so passes that touch spilled resources read them over Gen 3 x8.
- A dedicated copy queue for the staging uploads made slow mode permanent, which supports the queue-contention hypothesis.
- **Next proof:** a hardware-counter GPU trace captured **during** slow mode, to read per-queue occupancy.

---

## 7. Per-page coherence (unified-memory emulation): what happened

**Idea:** every 4 KiB physical page carries an authority: `GPU` (the valid copy is in VRAM), `CPU` (valid in RAM) or `BOTH`.
- A GPU write leaves the page `GPU`; nothing is copied back unless the CPU reads it.
- A CPU write, detected by write-watch, uploads only that page.
- A `BOTH` page with no new write costs nothing.

This is the right target: it removes the "prove nothing changed" cost at its root.

### 7.1 A deadlock in the first implementation

- **Symptom:** ~50–70 s after entering the world, the game stops producing frames. ~30 s later, the title's own watchdog ends it. VIctory logs no error.
- **Cause:** pages were marked `GPU` with the fence value of a submission **still being prepared**. When the CPU touched such a page, the fault handler waited on that fence with no timeout, **while holding a lock that the submitting thread also takes**. The fence could never be signalled.
- **Fix:** take GPU authority only **after** the submission is sent and its fence signal is queued, never wait on a fence that has not been sent, and never wait on any fence while holding a lock. No freeze from this cause after that.

### 7.2 A performance regression that was not solved

| Per frame | Old reconciler | Per-page model on |
| --- | ---: | ---: |
| CPU preparation | ~45–50 ms | **120–135 ms** |
| Refreshes | ~19 ms | **54–67 ms** |
| Helper GPU work | ~8.6 ms | **~23 ms** |
| Pages handled by the new model | — | 470–4,000 |
| Pages that fell back to the old path | — | **~0.9–1.0 million** |

Fallback reasons, per frame:

| Reason | Pages/frame | Share |
| --- | ---: | ---: |
| A shader write is pending on the range | 346–401k | ~35–40% |
| The shadow failed recently and was skipped | 291–369k | ~29–36% |
| Window, mapped or change-only shadow | 130–140k | ~13% |
| The GPU writes it and the result stays on the card | 82–87k | ~8% |
| The shadow is not in VRAM | 69–86k | ~7–9% |
| No mapping, no write-watch coverage, partial edge page, alias | ~10–20k | ~1–2% |

**Why it got slower:**
- The new model covered **roughly 0.05–0.44%** of the pages.
- A covered page **still went through the old path** at three points: compare, hash and prefetch in the current submission; the per-page loop of the readback relay; and the partial edge pages at each end of a shadow.
- So it layered per-page bookkeeping on top of the old reconciler instead of replacing it.

**What it takes to work:**
- cover the pending-writer and recently-failed cases, ~70% of the fallback together;
- make a covered page skip every old step before any per-page work;
- decide the fallback once per range, so that falling back costs no more than the old path alone.

The model is only worth enabling when under 10% of touched pages fall back, refreshes take at most 5 ms, and it never does more work than the old path.

---

## 8. Memory

| Item | Value |
| --- | --- |
| Process private memory | ~23 GB (working set up to ~20 GB) |
| Commit charge | ~45 GB |
| Local VRAM | ~8 GB, peaking at ~10.0 of a ~10.3 GB OS budget (~98%) |
| GPU resources in shared system RAM | ~3.5–6.3 GB |
| **Private memory not attributed to any VIctory category** | **~21 GB**. Attributing it by allocator is the next memory step |
| Retiring aliased window mappings plus capping staging memory | Private memory −0.6 GB, commit −1.0 GB, non-local GPU memory −0.5 GB, **disk reads −58%**, same FPS |
| Stutters (p95/p99 frames of 120–190 ms) | The GPU is **idle** during the spikes: memory or streaming, not GPU load |

---

## 9. Cached read corruption and suspected RAM instability

- **Signature:** a DirectStorage zlib decompression failure (`HRESULT 0x8007000D`) repeating **at the same file offset**, followed by a title crash or freeze. It happened twice in one day, in two different game archives. The second time came right after BIOS changes.
- **How to compare cached and unbuffered reads:**
  1. Read the failing chunk normally, through the OS file cache, and inflate it. It failed with "incorrect data check", always with the same wrong hash.
  2. Read the same chunk **unbuffered** (`FILE_FLAG_NO_BUFFERING`, offset aligned to the sector size). It came back **intact** and inflated to the expected size.
  3. The mismatch points to corruption in the cached read path. Unstable RAM is a suspect and needs independent confirmation.
- **Likely trigger:** changing BIOS settings, here to enable Resizable BAR, often resets the memory tuning (XMP, frequency, voltage) that had made the RAM stable.
- **Rule:** while the RAM is unstable, no measurement counts, and no crash should be blamed on the code before running this test.

---

## 10. Dead ends (do not repeat without new evidence)

| Idea | Why it failed |
| --- | --- |
| Translating the title's full barrier semantics | ~8 fps regression from handoff storms, plus invalid command lists. ~95% of the barriers are real dependencies anyway |
| Narrowing or skipping the title's barriers | Nothing to omit |
| Running the title's queues in parallel | ~90% of the work is on one queue |
| Cheaper ExecuteIndirect calls | Per-call cost is already negligible |
| Cutting only CPU work | The time saved turns into waiting on the GPU |
| Lower resolution, paging tweaks, texture-size reductions | No effect on the bottleneck |
| Backing shadows directly with guest memory (no copies) | Copies disappeared, but the GPU then waited on PCIe reads |
| A dedicated copy queue for the staging uploads | Every pass ~2× slower |
| Hoisting the indirect-argument clamps | Zero coverage |
| The per-page coherence model as implemented | CPU preparation went from 45 to 120–135 ms |

---

## 11. Resizable BAR

- Without ReBAR, the CPU sees only 256 MiB of VRAM at once, so all CPU-written data that the GPU reads lives in system RAM and crosses PCIe on every GPU read.
- With ReBAR, a CPU-mapped VRAM heap (`D3D12_HEAP_TYPE_GPU_UPLOAD`) becomes available. The CPU writes cross PCIe once, in the fast direction (posted write-combined writes), and the GPU reads locally.
- Enabling ReBAR in firmware **changes nothing by itself**: VIctory only benefits if its staging ring and its CPU-written shadows are actually allocated in that heap.
- **Estimated effect** (**hypothesis**): ~4–5 ms less GPU time on the staging uploads, plus less spill into shared memory (and, if hypothesis 2 in section 6 is right, a weaker slow mode), against 1–3 ms more CPU time for writes over PCIe. With the CPU as the limit on foot, that is 0–1 fps there. It could matter much more in slow mode.

---

## 12. Measurement lessons

- A new binary restarts itself once after its first ~30 s to warm the caches. Only the second process is representative, and the killed first process leaves a crash report that is not a crash.
- Logs are stamped in UTC. Convert to local time before correlating with anything else.
- The settings menu silently changed the emulated profile (console model, resolution, DLSS mode) between runs. Check the active profile before comparing two runs.
- Deep instrumentation (per-command tracing, per-pipeline windows, the GPU trace tool) perturbs FPS. In those runs, compare only the per-step milliseconds.
- Time-windowed traces that start at a fixed offset from process launch miss events the player triggers by hand, such as getting in a car. A trigger key works better.
- Never measure with the D3D12 debug layer on.
- Use the same scene, on foot, for ~2 minutes after loading. Driving triggers slow mode and makes runs incomparable.
- GPU counters in the trace tool need administrator rights, or the driver option that exposes them to all users.
- To check the link and BAR state, plus per-process GPU use: `nvidia-smi --query-gpu=clocks.gr,power.draw,temperature.gpu,utilization.gpu,memory.used,pcie.link.gen.current,pcie.link.width.current --format=csv -lms 1000`, `nvidia-smi -q -d MEMORY` (BAR1 size) and `nvidia-smi pmon -s um`.

---

## 13. Path forward, in order

1. **Stabilize the RAM** first; until then nothing measured is trustworthy.
2. **Finish per-page coherence properly** (section 7.2), or keep the old reconciler. This is the root-cause fix for the ~35 ms of CPU-side reconciliation. Mandatory rules: no fence wait while holding a lock, no wait on an unsent fence, GPU authority only after the signal.
3. **Use ReBAR:** allocate the staging ring and the CPU-written shadows in CPU-mapped VRAM, and move GPU-written shadows out of shared system memory into VRAM.
4. **Upload only the dirty 4 KiB pages** through the staging ring, not 64 KiB blocks. Target: from ~26 MB to under 8 MB per frame. A byte-compare shortcut caused visual corruption, so dirtiness has to come from write-watch.
5. **Capture slow mode** with hardware counters and read per-queue occupancy. At 30–50 ms per frame when it kicks in, it is the largest single cost.
6. **The title's translated GPU work:** split waiting from execution in the mesh passes and shorten the passes they depend on. Reaching 30 fps needs ~8 ms cut from the title's own work, on top of removing VIctory's overhead.
7. **Check why the PCIe link negotiates x8:** reseat and clean the card and slot. x16 doubles the bus bandwidth even on Gen 3.
8. Fix the 4 compute shaders that fail to translate, and attribute the ~21 GB of private memory no VIctory category accounts for.
