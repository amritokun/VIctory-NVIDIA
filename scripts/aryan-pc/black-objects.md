# Black objects (correct shape, black for seconds or for good): findings at 829188e9

Worktree: /home/claude/wt-black (branch claude-black). **No code changed.**
/home/claude/out/black-objects.patch is empty on purpose (see section 3).

## 0. Facts to fix before reading the logs

1. **The quoted log line is not from 829188e9.** The text "a pipeline creation method that is not
   implemented: the title goes without this pipeline slot=… calls=…" was removed in 5a00ea13
   (2026-11-28 00:35). 5a00ea13 is an ancestor of 829188e9. In 829188e9 the same call logs
   `method=DeserializeGraphicsPipelineStateX … "a pipeline made from loose parts"`
   (crates/victory-gpu/src/device.rs:779-789). So those logs came from an older exe. Ask which binary
   and log produced them.
2. **Some names in the brief do not exist anywhere in history.** `create_compute_fspx`, `FspxHead`,
   `compute_fspx` and `VICTORY_FSPX_PIPELINES` all return nothing from `git log --all -S`. The real
   pieces are:
   - 0x218: `f[67] = pipeline::deserialize_compute` (device.rs:962, pipeline.rs:1020-1034). It is gated
     by `VICTORY_DESERIALIZE_COMPUTE=1` (pipeline.rs:1007-1010, off by default).
   - When that is off, the call goes to `device::unknown_pipeline::<0x218>`. There
     `VICTORY_LOOSE_PIPELINES=1` (device.rs:722-723) builds a compute pipeline through
     `victory_shader::loose_compute`.
   - The containers come from `pipeline::fspx_container_parts` (pipeline.rs:963-999): an FSPX blob of
     kinds 0/1/6/7 inside a one-part DXBC container.
   - `create_loose_compute` and `VICTORY_LOOSE_COMPUTE` (pipeline.rs:896-927) are **dead code**: no
     slot points at them.
   - 0x1c8: `f[57] = unknown_pipeline::<0x1c8>` (device.rs:959). It always returns E_NOTIMPL with
     `out` null.
3. **What the old log counts mean.** The old build logged when calls ≤ 4 or calls was a power of two
   (5a00ea13^ device.rs).
   - 16 lines for 0x1c8 means 16,384 to 32,767 calls.
   - 13 lines for 0x218 means 2,048 to 4,095 calls.

   These are calls, not distinct pipelines, and two readings fit them equally well:
   - **(a) Mostly distinct pipelines with a fallback.** The title then gets them another way, most
     likely from a container through 0x50 or 0x2b0, as it does for compute through 0x1f0. Under this
     reading 0x1c8 is benign.
   - **(b) A few pipelines retried after each refusal.** A session of 20-30 minutes at about 30 fps is
     36k-54k frames, so 16k-32k calls is about one call every 1-3 frames. Under this reading a handful
     of graphics pipelines are permanently missing, which is exactly "black for good". 0x1c8 then
     becomes a prime suspect.

   The docs disagree as well. docs/loose-pipelines.md:6-9 says "For 0x1c8 nothing was seen to take its
   place". docs/troubleshooting.md:205 says 0x1c8 is "seen in runs that work fine too". Test 0 (section
   6) decides between the readings from logs the user already has.

## 1. What 0x218 and 0x1c8 are

- **0x218 `DeserializeComputePipelineStateX`.**
  - Description: root, packet (0x1c), metadata, CS code, CS metadata (`DeserializeCompute`,
    pipeline.rs:939-950).
  - The parts are FSPX entries 0/1/6/7, and loading them works. It is still **off by default for a
    measured reason**. A successful 0x218 makes the title skip its 0x1f0 container fallback.
  - With the fallback: 765 compute programs translated, 3 % of draws dropped. With loose parts: 225
    translated, 893 not, 29 % dropped, "the scene stayed grey" (pipeline.rs:902-907, 1001-1006;
    docs/loose-pipelines.md:23-33).
- **0x1c8 `DeserializeGraphicsPipelineStateX`.**
  - Description: root, packet, metadata, then 7 stages (PS, VS, GS, ES, HS, LS, FS) × (code, size,
    meta, size) (device.rs:675-686, 832-850, 880-897).
  - The six pairs actually used (docs/loose-pipelines.md:53-89) are:
    1. a register packet, 0x17c to 0x18c bytes (GFX10 context registers, order unknown);
    2. an input layout with semantic names and offsets;
    3. PS code (0x20-byte head; `v_interp`);
    4. PS metadata: version 2, `victory_shader::loose_metadata`
       (crates/victory-shader/src/native.rs:593-604; records 0x41/0x42/0x43 as in FSPX kind 7);
    5. VS code;
    6. VS metadata.
  - Only these parts of pair 1 are identified: the CB_BLENDn_CONTROL values (dwords 52-59) and the
    SX_MRTn_BLEND_OPT values (dwords 64-71).
  - Not decoded:
    - render-target formats, depth/stencil, rasterizer and topology;
    - the VS input VGPRs;
    - the PS interpolants, `SPI_PS_INPUT_ADDR` and `DB_SHADER_CONTROL`.

    The translator needs all of these as `StageIo` (what FSSM records give for containers).

## 2. Is there a graphics analogue of the 0x218 path?

The container side could be reused: `fspx_container_parts` plus the `hand_out` path that
`create_stream` uses (pipeline.rs:1121-1190, `host::GraphicsState::read`).

What is missing is the content:
- a `GraphicsState` (RTV/DSV formats, blend, depth, raster, topology, input layout);
- the per-stage I/O for `NativeProgram`.

None of that can be read from the packet today, and I have no dumps to work it out from.

## 3. Why 0x1c8 is NOT implemented here

- **Confidence is not reasonable.** The register order of the packet and the stage I/O are unknown.
  The docs warn: "a wrong guess draws garbage or hangs the card" (loose-pipelines.md:85-89).
- **The 0x218 precedent applies directly.** If the title does have a container fallback for 0x1c8,
  answering S_OK would make it skip a path that works for 16k+ calls. That would replace translatable
  containers with a lossy guess. Expect the same kind of drop as 0x218 (3 % to 29 % of draws), or
  worse, for graphics.
- **No build, no run, no dumps here.** A decoder written blind is not worth shipping, even behind a
  switch.

What would make it possible: a few hundred `VICTORY_DESERIALIZE_DUMP` folders taken next to the same
pipelines' 0x2b0 stream descriptions. Matching the registers against known D3D12 state would decode
pair 1.

## 4. Upstream

- origin/main has exactly one commit after 829188e9: 55d06914. It touches only
  `.github/workflows/spam.yml`.
- **Nothing to cherry-pick.** No upstream fix for black objects or for 0x1c8 exists.
- 9a02d21d, 5df268b8, b0c6fd12 and 5a00ea13 (the 0x1c8/0x218 logging, dump and compute load) are
  already in 829188e9.

## 5. Likely causes of persistent black objects, with evidence

**Mechanism.** Correct shape with black colour is what a deferred renderer shows when the depth or
pre-pass draw runs but the G-buffer/material draw does not, or when it samples a zero texture. The
G-buffer keeps its clear value of zero albedo. "Seconds" fits a pipeline still being made or a
texture refreshed later. "For good" fits a refused or untranslatable shader, a pipeline left out, or
a texture slot never refreshed.

1. **Draws dropped while their host pipeline is being made.**
   - A draw waits only within a per-frame budget: `VICTORY_PIPELINE_WAIT_MS`, 500 ms
     (crates/victory-gpu/src/pipeline/make.rs:503-514). After that it is dropped.
   - Screen passes get 10 s (make.rs:516-528). Skinned meshes wait only with
     `VICTORY_CHARACTER_WAIT=1` (make.rs:532-540).
   - The frame line shows `dropped N draws or dispatches (M being made)` (host.rs:14228-14233).
   - The per-reason `dropped …/frame without a host pipeline: {why}` lines exist **only in the
     diagnostics build** (host.rs:14284-14290).
   - The end-of-run warning `pipeline failures: … host pipelines failed …, N shaders do not translate`
     (pipeline/refused.rs:317-323) lists the permanent cases.
2. **Texture refreshes that do not wait (`VICTORY_TEXTURE_NO_WAIT=1`, set by `victory play`,
   apps/victory/src/play.rs:88).**
   - The code's own note: a staging buffer filled while the runtime remaps gets only the pages that
     are there. Earlier, levels became zeros: "2,382 [of 16,135] had zeros in the first level shown"
     (texture.rs:554-597).
   - A zeroed level is black at the distance that selects it. A texture "picked by index" has no next
     refresh.
   - Frame-line evidence: "texture refreshes that did not wait … {filled} first fillings …
     {short} of them with less than was mapped" (host.rs:13903-13911).
   - The earlier "neutral stand-in ≤ 2 frames" analysis does not cover this path.
3. **`VICTORY_LEAVE_OUT=02384a60fda6f2d0,731a39171b568298`** (make.rs:216-259; play.rs:124;
   menu.rs:275).
   - `02384a60fda6f2d0` is `CS_DefragHeap_ComputeRelocations`: GPU heap defragmentation that computes
     where blocks move (make.rs:218-221; draw.rs:20-43).
   - The repo calls it the decal heap's. But scripts/play-gta6-framegen.ps1:20-29 names it the "face
     mesh relocation" hash. Its comment, translated from Chinese, says that running it "fixes
     characters with only eyes and teeth visible and the face mesh missing".
   - So skipping it leaves data in the moved heap stale. Black or missing parts until the heap is
     written again is plausible.
   - `731a39171b568298` is the heat-haze / in-scattering full-screen pass (emit/mod.rs:188-206). It is
     post-process and unlikely to blacken single objects.
4. **`VICTORY_EARLY_DEPTH=1`.**
   - It gives D3D12 ForceEarlyDepthStencil only where the console's `DB_SHADER_CONTROL` bit 12
     DEPTH_BEFORE_SHADER is set and the program exports no depth (emit/mod.rs:174-230; lower.rs:1209-1216).
     That is faithful in principle, so it is a low suspect.
   - Confound: it is in the shader-cache key (shader_cache.rs:136-143). Flipping it re-translates every
     pixel program, so the first run after a flip drops many more draws while pipelines are made. That
     is itself transient black.
5. **`VICTORY_THIN=1`.**
   - Lists are translated on our threads later, out of call order (list/thin.rs:94-97). Known
     ordering hazard: bakes sampled textures whose upload had not run, coloured noise baked into
     clothes (thin.rs:56-79; mitigated by `VICTORY_THIN_BAKE=2`).
   - Frame generation needs THIN or `VICTORY_ASYNC_SUBMIT` (streamline.rs:845). Test with frame
     generation off, or set ASYNC_SUBMIT=1.
6. **`VICTORY_JOIN_PARTS=8`.**
   - Submissions are joined, and everything they refresh is brought up to date in front of the first
     part. Without that, "a later part's title bytes under an earlier part's declared writes would go
     missing" (host.rs:5100-5127). It is a stale-data hazard if a case is missed.
   - Live A/B (`VICTORY_AB`) exists only in diagnostics/ab builds (host.rs:5123-5126, ab.rs).
   - `joins()` returns (1,1), i.e. no joining, unless `ahead_of_writes()` is true. That needs
     `VICTORY_REFRESH_AHEAD` not set to 0, plus `wide_refresh()` and `watch::light()`
     (host.rs:5116-5118, 11980-11983). So `JOIN_PARTS=8` may already have no effect in this
     configuration, and a null result from test 7 should not be over-read.
7. **0x1c8 itself.** Only if the title has no fallback for some pipelines. Decide with test 8 below.
8. **Binds dropped for want of contiguous descriptor slots.** The frame line's "binds dropped for lack
   of contiguous slots for fresh descriptor tables: X/frame" (host.rs:14238). Check that it is 0.

## 6. A/B tests

Run each test on a warm second run, in the same spot, looking at the same object. Use
`victory.exe play <game> --set NAME=VALUE`; `--set` overrides the defaults, and an empty value is
kept as empty (play.rs:409-446).

0. **Free, from the logs the user already has.** Compare the timestamps of the old warning lines for
   0x1c8 at `calls=4096`, `8192` and `16384`.
   - Spread evenly through gameplay, at roughly one call every 1-3 frames: reading (b). Go to test 8
     next.
   - Bunched at loading screens or new areas: reading (a). 0x1c8 is probably benign.
1. **Baseline, warm.** Play the same build twice and note the frame line's `dropped N … (M being made)`
   and the end-of-run `pipeline failures:` line while the object is black. If the object is black
   only on the first run, the cause is pipeline making (cause 1).
2. **`--set VICTORY_PIPELINE_WAIT_MS=5000`.** Draws wait longer instead of dropping. If the black
   seconds go away (at the cost of hitches), cause 1 is confirmed. A longer wait only helps a shader
   that translates. If the `pipeline failures:` line lists the object's shader as untranslated, this
   test cannot change anything.
3. **`--set VICTORY_TEXTURE_NO_WAIT=0`.** Texture refreshes wait for remaps (more stalls). If the
   black goes away, cause 2. Middle ground: keep it at 1 and try `--set VICTORY_PAINTED_EVERY=4`.
4. **`--set VICTORY_LEAVE_OUT=731a39171b568298`.** The defrag runs; it costs about 5-12 ms of GPU a
   frame (make.rs:220-221; README-foxhound.md:33).
5. **`--set VICTORY_EARLY_DEPTH=0`, run twice** (the first run re-translates).
6. **`--set VICTORY_THIN=0`** (frame generation off, or add `--set VICTORY_ASYNC_SUBMIT=1`).
7. **`--set VICTORY_JOIN_PARTS=1`.**
8. **Diagnostic for 0x1c8:**
   `--set VICTORY_LOOSE_PSO_TRACE=1 --set VICTORY_LOOSE_PSO_TRACE_LIMIT=32768 --set VICTORY_DESERIALIZE_DUMP=D:\vicdump`
   (the dump folder must be outside the repo).
   - The number of folders = distinct graphics descriptions (capped at 4096).
   - In the log, after each `loose PSO rejected slot=0x1c8 seq=…`, look for a
     `container PSO creation slot=0x2b0|0x50` on the same thread right after. That would be the
     fallback.
   - Matching `pixel_hash` (record 0x43) against `dxbc=[pixel:…]` (DXBC HASH bytes 4..20) is the
     trace's intended correlation, but **it is not verified that they are the same hash**. Rely on
     seq and thread adjacency if they never match.
   - Rejections with no following creation are the pipelines the title goes without. Only then is
     0x1c8 worth decoding.

## 7. Uncertainty

Nothing here was run. The causes are ranked by how well they fit the symptom, not by measurement.
Test 1 and test 8 give the evidence that decides between the first group (causes 1-3) and 0x1c8.
