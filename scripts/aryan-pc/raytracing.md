# Ray tracing on VIctory-NVIDIA at 829188e9: what is slow, what is broken, what to try

Written 2026-11-29 from reading the tree at 829188e9, its docs, and upstream
`origin/main`. **Nothing here was built or run.** Line numbers are those of 829188e9
unless marked "patched".

## 0. Short answer

- **Upstream has nothing new for ray tracing.** `829188e9..origin/main` is one commit:
  55d06914, about spam posts. Here "upstream" is `origin` = trustno1-coder/VIctory-NVIDIA
  itself. Upstream VIctory and the forks the docs credit (Belobug, avatarmanz, fxceless,
  DexNom) were **not** scanned: only this remote was available. The audit's fix 7.3 (ray tracing served the wrong cached
  shaders) is **already in 829188e9**: `shader_cache.rs:124-134`, with its test
  `the_builder_beside_bvh_miss_changes_the_shader_cache_key` at `:1006`. So the user's
  build does not have the 7.3 bug. His *older fork* may have had it. That could be part
  of why its Series X picture showed magenta and green.
- **Slow (3 fps).** This sounds like the first minutes of a ray-tracing session, not the
  steady state. On an RTX 5080 the same switch gave 1-4 fps for about 3 minutes, then
  21-25 fps (`findings.md:230-245`). That is the same pattern as the user's 3 fps, not a
  separate fault. Those first minutes add up several one-off costs
  (section 2.1). The steady-state cost is about +10-15 ms on the CPU per frame, measured
  on the 5080. On a 12 GB RTX 5070 the GPU and video-memory costs are **not measured**.
- **Broken.** The likeliest causes, in order:
  1. Dynamic structures are copied over each other (B3).
  2. Accesses to pages that are not there are lost (B4).
  3. The ray-tracing programs were only ever validated on an AMD card with 64-lane waves.
     On NVIDIA's 32-lane waves their form is unknown (B5).
  4. The reflections' miss program is still left out when rays are real (B6).

  On the RTX 5080 (NVIDIA, 32-lane waves) the builder evidently ran:
  - 1.5 GB of arenas were made;
  - draws dropped went from 127 a frame to 1;
  - landing and copies went up by about 10 ms.

  Yet the picture still had "blown-out light and black patches" (`findings.md:204-249`).
  So "the builder is not running" (B2) is a quick check, not the expected cause. The
  patched F3 line answers it.
- **The look without ray tracing.** The cheapest levers are switches. Section 4 lists them.
- **Code.** One diagnostic-only change, commit a14f3e22 on branch `claude-rt`. The F3
  panel now says whether the builder actually runs, and counts its rests. It changes no
  rendering and does not touch the translator's hash.

## 1. How it fits together (for reference)

- `victory play` sets `VICTORY_AMBIENT=0.8`, `VICTORY_AMBIENT_AIR=1` and
  `VICTORY_BVH_MISS=1` (`apps/victory/src/play.rs:110-116`).
- The title's own `XboxBvhBuilder.dll` is loaded from the game folder. Two of its methods
  are wrapped to answer the compacted-size queries (`apps/victory/src/run.rs:1025-1049`,
  `crates/victory-gpu/src/dxr.rs`). There is no HLE replacement for the builder: its
  52 compute programs are translated like any others.
- `VICTORY_BVH_BUILDER=1` (F1 "RAY TRACING") lets the builder's dispatches run
  (`pipeline.rs:400-437`, `builder_allowed` / `builder_runs`). It also does four other
  things:
  - turns off `bvh_miss` in the translator (`victory-shader/src/emit/intersect.rs:100-112`);
  - stops skipping about 1,000 `CS_RaytracingResolve` shaders (`pipeline/make.rs:264-273`);
  - reserves 3.2 GB of low address space early (`upload.rs:136-140`);
  - switches the diffuse stand-in off unless `VICTORY_AMBIENT_RT` is set
    (`ambient.rs:158-176`).
- Traversal is the title's own compute code. Only `image_bvh*_intersect_ray` is emulated
  in DXIL (`emit/intersect.rs`).
- Structures live in "title memory by address": 64 KiB pages in 64 MiB arenas, with a
  directory, and with faults read back once a frame (`memory.rs:1-72`).

## 2. Why `VICTORY_BVH_BUILDER=1` is slow

### 2.1 First-session costs (they should fade in a second session, after a few minutes)

| # | Cost | Evidence | Size of fix |
|---|---|---|---|
| S1 | **Every cached translation misses.** The cache key is global, and with `BVH_MISS=1` it holds "rays walk" vs "rays miss every node" for *all* shaders. But only the roughly 64 programs that contain `image_bvh*` change. So the first ray-tracing session translates about 25.7k shaders again, while the game plays. | `shader_cache.rs:132-133`; `audit 7.3` says so ("translates its shaders once more") | **Small-medium**: put the bvh line only into the keys of containers whose code holds a MIMG opcode 0xE6/0xE7 (`gfx10/opcodes.rs:1171-1172`). A dword scan of the native code is enough, and a false positive is safe. Caveat: `build.rs:20` hashes `shader_cache.rs` into `VICTORY_TRANSLATOR`, so this edit itself invalidates everyone's cache once. Ship it together with other translator changes. |
| S2 | **About 1,000 `CS_RaytracingResolve` pipelines** are made only with the builder. They are long compute pipelines and clog the compile queue. | `make.rs:264-273`, `make.rs:96-98` | Inherent; it can be warmed ahead. **Small**: see S3. |
| S3 | **The warm-up mark ignores ray tracing.** A first start preloads every shader once per `victory.exe` hash, and only when `VICTORY_FRAMEGEN=1`. The launcher sets that when DLSS frame generation is ready *or* on (`framegen_x = Some(0)`, "ready, off", `play.rs:466-470`). Turning ray tracing on later never preloads under the new key. | `play.rs:1284-1296`, `warmup_mark` `:1135-1139` | **Small**: put the effective `bvh_miss` state into the mark's name. For now: run `victory preload` / `victory warm --used` with *the same* environment (`VICTORY_BVH_MISS=1 VICTORY_BVH_BUILDER=1`), or its keys will not match. |
| S4 | **The builder's 52 pipelines are made synchronously** on the thread that records the builder's first dispatch (`draw.rs:4698`, `:6538`; which thread that is, I did not check), while the `BUILDER` lock is held (`make::now` calls `make()`). | `pipeline.rs:419` (unpatched numbering), `make.rs:756-762` | Small, if warmed; a stall of unknown length otherwise. |
| S5 | **The static world's packed structures are unpacked on the card** as they stream in. That means 700-1,040 builder dispatches a frame and 30-75 MB of packed structures every 10 s. Also 500-1,050 pages a frame are touched that have no copy yet (each is a lost access, and the page only arrives next frame). This lasts about 2 minutes, then falls to 180-280 dispatches a frame. | `findings.md:238-241`, `memory.rs:28-41` | **Medium**: spread it over frames, or pre-unpack. This is inherent to running the title's own builder. |

### 2.2 Steady-state costs

| # | Cost | Evidence | Size of fix |
|---|---|---|---|
| R1 | **CPU (submitting thread) +10-15 ms a frame.** On the RTX 5080, on the boat: copies 10.0→15.1 ms, copying back 5.2→9.1 ms, landing merges 1.6→4.9 ms, landing threads waiting 1.1→9.5 ms. In all, 28→42 ms a frame, 35→23.5 fps. The card kept its headroom. | `findings.md:204-225`; audit §8 phase 4 ("+10 ms of landing and copies") | **Large**: the audit's phases 2 and 3 (unified memory; the submitting thread). This is the same bottleneck as without ray tracing. |
| R2 | **GPU time.** On the RX 7900 XTX, about +40 ms of card time a frame. In the dorm: `CopyForBVHUpdate` 13.3 ms in 63 dispatches (before the bounds fix), traces 24 ms (`RaytraceVBuffer` 7.9, screen probes 6.4, irradiance cache 3.5, primary probes 2.3, shadows 1.6). The memory-by-address directory lookup sits on every node load. On the 5080 it was hidden. **On a 5070 (about 57% of a 5080's shader units) it may not be. Not measured.** | `fork-ray-tracing.md:3-7,150-153` | Medium: a census per pass with the card's timestamps, then target the top passes. |
| R3 | **Video memory on 12 GB (unmeasured, plausible).** Arenas took 1.5 GB in 25 arenas on the 5080. The arena cap is 4 GiB (`shadow.rs:725-731`, `VICTORY_MEMORY_CARD_MB`); above it the card side goes to PC memory ("spilled"), and traversal then reads over PCIe. Pages taken by faults are budgeted at 1 GiB (`memory.rs:120-131`). Add Series X textures and DLSS FG (1.5-2 GB) on 12 GB, and WDDM demotion is possible. | the numbers above; F3's `VRAM x/y GB SHARED z` line | Unknown until measured; Series S is the cheap check. |
| R4 | `VICTORY_BVH_SIZES_WAIT=1` costs about 20 ms and does not help. It is off by default, so it is not the cause unless he set it. | `fork-ray-tracing.md:120-121` | n/a |

**Shader translation of ray-tracing shaders** is a one-off (S1-S3). It is not a per-frame
cost.

## 3. Why the picture with `VICTORY_BVH_BUILDER=1` is broken

| # | Cause | Evidence | Status / size |
|---|---|---|---|
| B1 | Wrong cached shaders (audit 7.3). | `shader_cache.rs:124-134` | **Fixed in 829188e9** (before the release). It may have been present in the older fork that showed magenta and green. |
| B2 | **"Asked" is not "running".** The builder's stages run all or none. If any builder pipeline lacks a host pipeline, `builder_runs` holds every stage off (`pipeline.rs:408-437`), and any unbound stage makes it rest for 2 frames (`draw.rs:4729-4733`, `pipeline.rs:389-397`). But `bvh_miss` is decided from the environment variable alone (`intersect.rs:108-111`). So while the builder is off or resting, the title's traces **walk memory nothing built**: the magenta garbage `BVH_MISS` exists to stop. Meanwhile the stand-in runs again (`ambient.rs:163`). The F3 panel said "RAY TRACING ON" from the variable (`host/panel.rs:341`). The RTX 5080 run suggests the builder does run on NVIDIA (arenas made, dropped draws 127→1), so on the 5070 this is a check, not the expected cause. | as cited | **A quick check, now diagnosable** (my commit): F3 shows `RAY TRACING ON` only while it runs; otherwise `RT ASKED: BUILDER OFF / RESTING / WAITING`, plus `RESTED n`. Also look in the log for "structure builder stays off" (which hashes are missing) or "rests". Fixing a missing builder program: **medium**. |
| B3 | **Dynamic structures overlap.** The title reads a compacted size 1-2 frames after asking, and our submissions land late, so its copy writes over neighbouring structures. `VICTORY_BVH_SIZE_ANSWER` (on by default) mitigates this. The 5080 trace summary still shows hundreds of copies landing on others after loading and at cutscene changes, and next to none in a steady scene. | `fork-ray-tracing.md:114-145`, `dxr.rs:1-20` | Open. **Medium-large**: the title's read must see a size that is right. That needs submission timing (audit phase 3) or the full answer of the size for every query kind. |
| B4 | **Lost accesses.** A page not mapped when a shader touches it reads 0, and a store to it is dropped. The page is mapped from the next frame on. That is 24-90 pages a frame in steady play and 500-1,050 in the first minutes. The effect is wrong or missed hits, black patches and flicker. | `memory.rs:28-31`, `fork-ray-tracing.md:147-149,160-163`, `findings.md:222-223` | **Medium**: pre-map more (a whole structure by its header size), or a retry pass. |
| B5 | **The wave32 host is unvalidated.** The builder (52 programs) and the traces (59 of 64) were validated on an RX 7900 XTX, which runs 64-lane waves natively. NVIDIA runs 32-lane waves, so 64-lane programs become exact, folded, "local waves" (APPROXIMATE) or refused. The traversal stack in shared memory and ballots over 64 lanes are exactly what the APPROXIMATE form gets wrong. 22-24 wave64 programs have no wave32 lowering at all, and two of them were created in the 5080 runs (`6b82bc7d22016cb5`, `a10179ab7eda0dc3`, compute; which programs they are is unknown). This is a strong suspect for "Series X blotches while Series S looked mostly right": the two profiles' variants and group shapes differ. | `fork-ray-tracing.md:40-41,55-58`, `wave64-folded.md:12-30`, `findings.md:257-262` | **Unknown → medium-large.** First a census (stage 1 below). |
| B6 | **Reflection misses are left out even with real rays.** `sky_miss_left_out` drops `CS_RayMiss` for opaque and transparent surfaces in every run (`draw.rs:4794-4805`, applied at `:6554-6557`). That was right only when every ray missed: it fixed white grain on the parquet, e2d7854e. With the builder, rays that really leave the world get no sky: they keep what the screen-space pass found, or stale bytes. The likely look is dark or stale reflections outdoors. | as cited | **Switch-only test now**: `VICTORY_RAYMISS_KEEP=1` with ray tracing. **Small fix** later: let `sky_miss_left_out` return false while `builder_runs()`. (It only affects RT-on rendering; not done here, to keep the patch rendering-neutral.) Only the indirect path checks it; a direct dispatch of the miss program is not left out (`draw.rs:4769` vs `:6554`), which I did not follow up. |
| B7 | **With ray tracing, the magenta/violet filters and clamps are off.** The stand-in is skipped while the builder runs, and its filter of probe garbage (`ambient.rs:622-639`) and its bounds go with it. Whatever B2-B5 produce reaches the screen unfiltered. | `ambient.rs:170-176` | **Switch-only**: `VICTORY_AMBIENT_RT=0.7,1.5`. This is a band around the estimate, from avatarmanz 77137b9 / 126acb3. |
| B8 | Five shadow-mask trace programs do not translate (a structure's address in a descriptor picked by a computed index). No run so far has created them. | `fork-ray-tracing.md:156-159` | Medium, if they ever show up. |
| B9 | The instruction's rounding, the tie order and the edge cases are assumed, not documented. | `fork-ray-tracing.md:164-166` | Small effect, expected. |

## 4. The look without ray tracing: why flat, hazy and washed out, and switches to try

How the stand-in works:
- It is the mean of last frame's on-screen radiance, spread over 64x36 cells to 160x90
  points, with a weak directional term (`ambient.rs:406-436`, `:616-618`).
- The light the title's resolve left is raised to **at least 1x the estimate everywhere**
  (`least` = 1 without ray tracing, `ambient.rs:244-248`, `:646`).
- The only occlusion is a crease shade of radius 0.6 m (`:574-590`).
- Part of the estimate is its own light, reflected back: about 1.9x one bounce on pale
  walls (`ambient.rs:274-288`).

Together that is a uniform, fairly bright fill: flat and washed out.

The haze is the title's in-scattered air. The probes keep the sky's light indoors, and the
air scattering is capped at `VICTORY_AMBIENT_AIR` times the light around
(`ambient.rs:439-458`).

Unverified hypotheses (stated, not promised):
- The ray-traced lamp and sun shadow programs (`CS_TraceShadowRays_Fullres`,
  `CS_GenerateShadowMasks_Raytraced`) find no occluder under `BVH_MISS` (`intersect.rs:190-207`),
  so some light leaks where geometry should shadow it. That would add to the flatness.
  There is no cheap fix.
- The reflection stand-in's per-channel clamp (`ambient.rs:505-506`, each channel
  independently 0.1-3x) could explain the green or purple vehicles seen when it was on
  (0338ec6c).

How to run the tests. Use `victory play ... --set NAME=VALUE`:
- `--set` wins over the F1 menu file and the defaults (`play.rs:500-514`).
- Every switch is read once, so each test is a fresh start.
- Release builds have no live `VICTORY_AB`.
- Compare from the same save and the same spot, indoors and outdoors.
- These switches are not part of the shader key, so none of them retranslates anything.

| Test | What it should change (expected, not promised) |
|---|---|
| `--set VICTORY_AMBIENT_ONCE=1` | Removes the stand-in's own light coming back into the estimate. The result should be darker and less washed out, with more contrast in pale rooms and around lamps. **First thing to try.** |
| `--set VICTORY_AMBIENT=0.5` (also try `0.65`; `0` = off for reference) | Less fill in shade, more contrast. Interiors get darker; the risk is black rooms. |
| `--set VICTORY_AMBIENT_SHADE=2,1.2` (default `1,0.6`) | Stronger and wider crease shade, like ambient occlusion. Corners and under-objects get darker, so less flat. The risk is dark halos at depth edges. |
| `--set VICTORY_AMBIENT_AIR=0.5` (also `2`, and `0` = the title's own, unbounded, for reference) | Lower means less glowing haze or veil and more distant contrast. The risk is fog that is too dark toward windows and sky. `0` shows how much of the haze is the probes' sky light. |
| `--set VICTORY_AMBIENT_CHROMA_SCRUB=1` | Drops acid-green and electric-cyan spikes on foliage edges, left there by stale probes. |
| `--set VICTORY_SHADOW_LIFT=0` | A saved "gray shadow lift" brightens every dark pixel, which looks washed out. It is live in F1; check that his menu file does not hold one. |
| `--set VICTORY_AMBIENT_SPECULAR=1` | Off by default because whole vehicles went green or purple. Under the defaults the opaque and alpha miss dispatches are left out (B6), so where it applies at all is unclear. For one comparison only. |
| Avoid `VICTORY_PROBE_NEUTRAL` | It replaces probe colour with grey, so it is flatter by design. |

Combined candidate after the single tests: `--set VICTORY_AMBIENT_ONCE=1 --set VICTORY_AMBIENT=0.65 --set VICTORY_AMBIENT_SHADE=1.5,1.0 --set VICTORY_AMBIENT_AIR=0.6`.

Tests with ray tracing on:

| Test | Purpose |
|---|---|
| `--set VICTORY_BVH_BUILDER=1`, **second session**, judged after 5 minutes of play | Separates S1-S5 from R1-R3. Note the F3 frame, VRAM/SHARED and the ray-tracing line (patched build). Also the log's 10-second "title memory by address" line. |
| `... --set VICTORY_BVH_TRACE=1` | Every 600 frames, "bvh trace summary": copies that land on other structures (B3). |
| `... --set VICTORY_RAYMISS_KEEP=1` | B6: the sky in real misses. Expected: fewer dark or stale reflections outdoors. |
| `... --set VICTORY_AMBIENT_RT=0.7,1.5` (+ `VICTORY_AMBIENT_CHROMA_SCRUB=1`) | B7: the title's traced diffuse light, kept in a band. Expected: fewer black rooms and fewer coloured blotches. |
| Same with `--series-s` | VRAM pressure (R3) and the profile-dependent blotches (B5). |

Ask the main agent to fetch from his logs:
- the settings line at the start;
- "structure builder runs" / "stays off" (with `which=`) / "rests";
- "title memory by address" lines;
- any "no wave32 lowering" or APPROXIMATE lines naming `CS_ScreenProbes`, `RaytraceVBuffer`,
  `TraceShadowRays` or builder programs.

## 5. A staged plan for ray-traced lighting on NVIDIA at playable speed

Each stage gives something that can be built and judged. The sizes are rough.

| Stage | What | Judged by | Effort | Risk |
|---|---|---|---|---|
| 0 | The diagnostic panel line (done). A one-page RT run book: second session, 5 min, the log lines above. | F3 says ON or why not; a log set from one run | done / 0.5 day | none |
| 1 | **Wave32 census of the ray-tracing programs.** Run `victory shaders` with `VICTORY_HOST_WAVE=32 VICTORY_WAVE_WHY=1` under `BVH_MISS=1 BVH_BUILDER=1`. List every builder program (52), trace program (64) and resolve program as exact, folded, APPROXIMATE or refused. Name the two hashes from findings.md:261-262. | A table; whether any builder program is refused (that alone explains B2) | 1 day | Low |
| 2 | **Builder whole on NVIDIA.** Fold or lower whatever stage 1 shows refused or approximate in the builder and traversal. The GPU tests over `bvh.rs` cases already exist; extend them to folded traversal with an LDS stack. | Log "builder runs" on the 5070; GPU tests bit for bit | 3-10 days | **High**: wave64 semantics in traversal loops |
| 3 | Cheap correctness: `sky_miss_left_out` off while `builder_runs()` (B6); `bvh_miss` decided at run time from `builder_runs()`, so a held-off builder makes rays miss and not walk garbage (B2: a per-dispatch root constant, which changes the translator's key once); the per-container cache key (S1); a warm mark per ray-tracing state (S3). | A/B screenshots; a second RT session without retranslation | 2-4 days | Medium (translator key churn) |
| 4 | Structures right: lost accesses (B4: map whole structures by their header size before a builder dispatch reads them) and compacted-size races (B3). Judged by `BVH_TRACE`'s summary going to about 0 copies landing on others, including at cutscene changes. | trace summary; no black patches | 1-3 weeks | High: timing-dependent, needs runs |
| 5 | GPU cost on a 5070: per-pass card timestamps with the builder; the directory lookup per node (`memory_near` already caches the page); `CopyForBVHUpdate`; trace resolution where the title allows it (Series S variants as a lower-cost option). | ms per pass before and after | 1-2 weeks | Medium |
| 6 | CPU cost (R1): this is the audit's phase 2 (unified memory: lazy landing, fewer copies back) and phase 3 (the submitting thread). The +10 ms is that same machinery under more pages. | 5080/5070 frame line: preparing, landing, copying back | weeks (large) | High; it is also the non-RT bottleneck |
| 7 | Hybrid fallback: keep `VICTORY_AMBIENT_RT`'s band on by default with ray tracing until stages 4-5 settle. Then lower the floor. | Screenshots against retail | 1 day | Low |

"Playable" means about 30 fps. With ray tracing that needs R1 (the same problem as 30 fps
without it, per `findings.md:224-225`) plus stages 2-5. Nothing in the tree shows that
60 fps with ray tracing is reachable (audit §8 phase 4).

## 6. Code in this pass

Commit a14f3e22 on `claude-rt`; the patch is at `/home/claude/out/raytracing.patch`.
- `crates/victory-gpu/src/pipeline.rs`: `BuilderState`, `builder_state_of` (pure),
  `builder_state()` (never waits: `try_lock`; a busy lock reads as Waiting), and the
  counter `BUILDER_RESTED`, incremented in `builder_rests`. Test:
  `the_builder_state_tells_off_and_resting_from_running`.
- `crates/victory-gpu/src/host/panel.rs`: `rays_line`. The F3 line now reads
  `RAY TRACING ON [RESTED n]` only while the builder runs, and otherwise
  `RT ASKED: BUILDER OFF|RESTING|WAITING`. Test:
  `ray_tracing_is_on_only_while_the_builder_runs` (states, the 40-column box, glyphs).
- No rendering change, and no file in the translator's hash (`build.rs:19-26`) was
  touched, so his shader cache stays valid.
- **Not compiled or tested here.** There is no Windows toolchain, and the pinned 1.98.1
  and crates were unavailable offline. Before using the build, run
  `cargo clippy -p victory-gpu --all-targets -- -D warnings` and
  `cargo test -p victory-gpu the_builder_state ray_tracing_is_on`.
