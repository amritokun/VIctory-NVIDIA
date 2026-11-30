# A/B of `VICTORY_DUE_HOT_FIRST` at 37bce66, and the GDKX contracts behind the next fixes (30/11/2026)

RTX 5060 8 GB, Ryzen 5 9600X, 16 GB of RAM, Windows 11. Binary built from `37bce66c` exactly (PR #2334 head), in a
checkout of its own (`D:\VIctory-NVIDIA-ab37`). Preset of `docs/prompt-reprise-pr-2334.md` (`--series-s --res 1440
--dlss quality --framegen 2 --fg-type auto --fps 1000`, `VICTORY_LOG=info`, `VICTORY_MEM_ATTRS=1`,
`VICTORY_SAMPLED_MARKS=1`, …), each run with its own `VICTORY_CACHE_DIR` and `VICTORY_DATA_DIR` copied from one
reference copy (4.79 GB cache, 111,951 files, and the saves), so every run starts from the same state.

## Protocol

Four runs planned, alternating: default (setting absent), `VICTORY_DUE_HOT_FIRST=0`, default, `=0`. Same save, then
the camera left still for 60 s in the world, so the same shot can be compared. The setting is checked in each log's
switch line.

The pad replay from v2026.11.29.02 (`VICTORY_INPUT_REPLAY`, 1082df39) was not used: it is not in the PR, and in
replay the recorded readings replace the pad from the first frame, so the menus cannot be driven by hand while
loading times (several minutes) vary too much for a timed replay.

## Run 1: default (30/11 00:29, log `victory-nvidia-play-20261129-232904-27812.log`)

Closed by its window, 6 min 51 s. Free RAM at launch **4,060 MiB, with Firefox and Edge open** (the reference runs
had 8,419 and 9,034 MiB). `VICTORY_DUE_HOT_FIRST` absent, as the header shows.

| Whole log, `scripts/bench.py` | Parent 4c20058 (22:50) | 37bce66 (23:00) | Run 1, 37bce66 |
|---|---:|---:|---:|
| fps p10 / median / p90 (world lines) | 4.7 / 13.2 / 16.2 | 2.3 / 8.3 / 11.3 | 0.7 / 13.7 / 16.7 |
| buffer copies, ms/frame (world) | 56.6 | 106.1 | 267.8 |
| submitting thread, ms/frame | 90.2 | 49.6 | 140.4 |
| card memory in use MB, mean / max | 4,699 / 6,239 | 3,159 / 5,924 | 5,094 / 6,694 |
| texture queue full (no room) | 40 / 54 | 13 / 32 | 50 / 69 |
| textures due, mean / max | 14,582 / 29,016 | 10,860 / 33,042 | 15,967 / 32,805 |
| stale copies / out of VRAM | 0 / 0 | 0 / 0 | 0 / 1 |

On the whole of run 1: 30 "a texture picked by index changed after its upload with nothing to tell of it" (19 in
the first minute in the world), 6 "prelude upload left out", 2 "HERO LEAD" (below), and 12 "no shared buffer"
(0x8007000E, 5 to 6 MB each, all at 23:31:54) while RAM was short.

**Limits.** One run of four. With 4 GB free the PC paged: copies cost 268 ms a frame and the p10 fell to 0.7 fps, so
this run measures paging more than the queue's order. The reference runs also had `VICTORY_STARTUP_TEXTURE_WAIT=1`,
this one does not. Nothing here supports or rules out an effect of `VICTORY_DUE_HOT_FIRST`. The three other runs
are still to play, with other programs closed.

## Run 2: `VICTORY_DUE_HOT_FIRST=0` (00:46, log `victory-nvidia-play-20261129-234620-31988.log`)

Free RAM 7,721 MiB, Edge open. 45 s window from the first line at 2,000 draws or more:

| 45 s window | Run 1, default | Run 2, `=0` | 37bce66 (23:00) | 4c20058 (22:50) |
|---|---:|---:|---:|---:|
| fps p10 / median | 0.2 / 0.7 | 1.5 / 4.2 | 1.9 / 8.3 | 2.6 / 5.6 |
| copies, ms/frame | 1,344 | 173 | 105 | 85 |
| submitting thread / refreshes, ms/frame | 750 / 436 | 211 / 96 | 109 / 56 | 206 / 133 |
| textures due, mean | 14,060 | 19,931 | 27,960 | 27,844 |
| "changed after its upload", "prelude left out" | 0, 0 | 3, 0 | 0, 0 | 4, 1 |

The spread from RAM and route is far larger than any effect of the setting: not conclusive. No visual note in the
same shot for these two runs.

## `VICTORY_PORT_CONSTANTS=1` on the same binary (01:06, log `victory-nvidia-play-20261130-000621-18648.log`)

Unattended: Enter sent to the window from 10 s after launch every 15 s until the title left its waiting screen, 60 s
in the world, closed by its window. Free RAM 8,237 MiB. 0 stale copies, 0 out of VRAM. `xmem::arrange()` gave the
2,944 pages of the 32-bit graphics heap their section's slices in address order (`not_fresh=0`), the 185 MB heap
opened in place, and the 174 MB title buffer in it lost its host copy: class 7 went from 174.1 MB of host copies and
26.4 GB refreshed on the submitting thread (run 2) to 0.1 MB and 0.1 MB; host copies in the PC's memory from about
4.2 GB to 3.2 GB; refreshes on all threads in the last lines from 77–89 to 56–60 ms a frame. The 45 s window at world
entry (streaming) does not show a gain yet: one short run. A first try with a single Enter at 10 s stayed on the
waiting screen for 12 minutes and was closed.

### Longer unattended pair: the cost moves to the GPU (01:10 and 01:15)

Logs `victory-nvidia-play-20261130-001036-22964.log` (without) and `...-001529-31428.log` (with), 180 s still in
the world each, closed by the window, 0 stale copies, free RAM 9,255 and 10,356 MiB. Steady state (60–180 s): fps
median 16.5 → **8.5**, CPU copies 96.3 → 23.6 ms, **GPU 3.0 → 50.0 ms**, "changed after its upload" 5 → 63. The
in-place heap is the PC's RAM, so the shaders reading the 174 MB buffer go over PCIe (about 10 GB/s against about
430 GB/s from VRAM on this card). **`VICTORY_PORT_CONSTANTS=1` is a regression as it is; do not turn it on.** It does
show that about three quarters of the steady-state copy time is this one heap. Next: keep the heap in place as a
source only, and carry the bytes the title wrote into the card copy with the GPU's copy engine.

## `VICTORY_REFRESH_BESIDE=1` on the same binary (01:25, log `victory-nvidia-play-20261130-002539-20808.log`)

Carrying the bytes into the card copy with the GPU's copy engine was dropped: the CPU side of a card copy is also the
reference of the three-way merge that lands what shaders wrote, and making the title's memory that reference would
let an old card value overwrite a fresh title write. `VICTORY_REFRESH_BESIDE=1` (already in the PR) keeps the copies
where they are and runs them on the kept threads, waited for only where order requires.

Same protocol as the unattended pair, compared with its run without (`...-001036-22964.log`): 180 s still in the
world, closed by its window, 0 stale copies, 0 out of VRAM, 0 ERROR lines.

| | Without | `VICTORY_REFRESH_BESIDE=1` |
|---|---:|---:|
| steady state (60–180 s): fps p10 / median / p90 | 6.5 / 16.5 / 17.6 | **16.7 / 17.5 / 18.8** |
| steady state: ms/frame mean | 172 | **57** |
| steady state: copies, submitting thread, refreshes (ms/frame) | 96.3, 79.2, 46.6 | 32.7, 55.1, 28.9 |
| steady state: "changed after its upload", queue full lines | 5, 195 | **150**, 342 |
| world entry (45 s): fps p10 / median, copies ms | 1.4 / 4.2, 155.7 | 0.6 / 3.6, 278.4 |

The lows rise sharply in steady state (fewer long frames). World entry is not better in this single pair. Late
texture changes grow from 5 to 150: whether that is more frames uploading more, or the order of uploads against
refreshes running beside, is not established yet, and it is the first thing to check before recommending the switch.

## A reproducible texture defect: a placed view over a copied texture ("HERO LEAD")

Two lines of run 1:

| | View | Texture the host copied into |
|---|---|---|
| 1 | BC6H (95), 512×512, 6 levels, at 0x638400000, offset 0 | BC7 (98), 1024×1024, 1,441,792 bytes copied, at 0x638400000 |
| 2 | BC1 sRGB (72), 1024×1024, at 0x706205000, offset 20,480 | BC3 sRGB (78), 1024×1024, at 0x706200000 |

A first reading took this for a GPU copy the view never saw. It is not: both are **memory reused** by another
texture. Case 1 is a 6-face cube map with 10 levels at the start of a 1-face texture with 9 levels; case 2 has
8-byte blocks in a texture of 16-byte blocks. Views that *are* the copied texture are already served from it
(`texture_at`: same layout, or same size and block size through a GPU copy of the levels), and filling these two
from title memory is right; carrying the copy's bytes into them would show wrong texels.

The real risk is elsewhere. Textures made for views live for the whole run, so the copied texture's address stays
in `HOST_WRITTEN_AT`. A **later** view with the old texture's layout at the same address (a streaming pool) would be
sent back to the old copy and show the wrong texture. `VICTORY_HOST_WRITTEN_REUSE=1` (off by default, branch
`claude/placed-view-copy`, 955c9633, `docs/placed-view-hero-lead.md`) forgets that address when a view of another
layout lands on it; the log then says "a placed texture view of another layout lies in the memory of a texture the
host copied into: the memory holds another texture now" at INFO, and HERO LEAD stays only for unclassified cases.

The 30 "changed after its upload" are not this mechanism: they are writes by the title (19 when entering the world,
painted by another view within 4 to 17 frames; 11 on two 55 KiB textures rewritten every ~13 frames). The existing
`VICTORY_PAINTED_EVERY` addresses them and was not set; `=4` is the value to try.

## GDKX contracts checked (Markdown docs of the user's GDKX kit, nothing copied into the repository)

- **`XALLOC_ATTRIBUTES`**: ObjectType 14 bits, PageSize 2 (0 = 4 KB, 1 = 64 KB, 2 = 2 MB), AllocatorId 8, Alignment
  5 (log2), MemoryType 4, Address32BitMapping 1. MemoryType 0x2 and 0x4 are the GPU read-only types. Direct3D's
  allocations carry AllocatorId 128 and an object type (resource, dynamic resource, staging, shader, tiled…), but
  here Direct3D is ours, so no such allocation reaches XMem.
- **`XMemVirtualAlloc`**: `PAGE_GRAPHICS_NOACCESS` 0x800, `_READONLY` 0x1000, `_READWRITE` 0x2000, `_EXECUTE*`
  0x4000–0x10000, `_COHERENT` 0x20000, `_NOCACHE` 0x40000, beside the host protection bits.
- **`XMemMapPhysicalPages`**: the range must be reserved first with `MEM_RESERVE`, 64 KB or 2 MB pages and
  `XMEM_MAPPABLE`. Pages take their reservation's protection, mappings of the same pages must agree on caching, and a
  null page array decommits. In the game, the 185 MB below-4 GB graphics heap is one physical allocation mapped in an
  order that is not the addresses' (3rd, 4th, 1st, 2nd part), which is why the in-place port refuses it.
  `VICTORY_XMEM_ORDERED` (in progress) gives the pages their section offsets in address order at first map.
- **Sampler feedback**: `D3D12_SAMPLER_FEEDBACK_TIER_XS` (0, 0.9 = 90, 1.0 = 100, 1.x = 101 on Series consoles),
  `CreateSamplerFeedbackUnorderedAccessView(X)`. We report tier 1.0 (`device.rs`), and in run 1 the game called no
  method we leave unimplemented ("method not implemented" is logged once per slot, and appears nowhere). So sampler
  feedback is not what keeps textures low or late in this scene.
