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
