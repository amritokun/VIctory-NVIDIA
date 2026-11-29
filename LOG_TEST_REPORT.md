# VIctory-NVIDIA - Game Test Log Report

Source: `C:\Users\REDACTED\AppData\Local\victory\logs` (10 play logs, 2026-11-28, 16:11-16:30 UTC)

## 1. Test environment (from the logs)

- GPU: NVIDIA GeForce RTX 4070 SUPER, driver 621.24.0, Windows build 10.0.26300
- Streamline SDK 2.14.16: DLSS Super Resolution, DLSS Frame Generation and Reflex all reported as supported
- Title: REDACTED Xbox build `930.048.020-vb_sub_story` (`game_scarlett_master.exe`), launched through `victory.exe play ... --res 1440 --dlss quality --fg-type auto --fps 1000`
- TDR: level=3, delay=8 s

## 2. Run overview

| # | Log start (UTC) | Size | Profile / DLSS mode | WARN | Result |
|---|---|---|---|---|---|
| 1 | 16:11:10 | 0.6 MB | series-s, DLAA | 36 | Title crash (Breakpad minidump) about 6 s after start |
| 2 | 16:11:20 | 0.6 MB | series-s, DLAA | 36 | Title crash about 6 s after start |
| 3 | 16:11:30 | 1.3 MB | series-x, quality | 37 | Ran about 70 s, then the settings menu restarted the game |
| 4 | 16:12:45 | 0.6 MB | not checked in detail | 36 | Title crash about 6 s after start |
| 5 | 16:13:28 | 0.6 MB | not checked in detail | 36 | Title crash about 6 s after start |
| 6 | 16:13:39 | 0.6 MB | not checked in detail | 36 | Title crash about 6 s after start |
| 7 | 16:13:52 | 0.6 MB | not checked in detail | 36 | Title crash about 6 s after start |
| 8 | 16:14:03 | 1.3 MB | not checked in detail | 37 | Ran about 70 s, then the settings menu restarted the game |
| 9 | 16:15:18 | 2.6 MB | series-s, quality | 64 | "First start of this victory.exe: warmed up; the game starts again", restart after 10 s |
| 10 | 16:16:25 | 13.7 MB | series-s, quality, FG on | 288 | Longest session (about 14.5 min), ended by closing the window |

No `ERROR` level line appears in any log. Failures show up as WARN lines and as the title's own Breakpad crash handler.

## 3. Findings

### 3.1 Crashes (runs 1, 2, 4, 5, 6, 7)
- Each of these runs stops about 6 s after the start. The game's own Breakpad handler writes `crashcontext.log` and a minidump (about 32 MB) and tries to upload it.
- The upload is blocked by the emulation layer (`HTTP connection blocked destination=submit.backtrace.io:443`). This is expected and harmless.
- The play logs do not contain the crash cause. The crash context is in `%LOCALAPPDATA%\VIctory\data\7952987A\crashes.log` and in `...\temp\victory-<date>-<time>-<pid>.crash.log`. These files are needed for debugging (the repo README asks for them).
- The same crash repeated six times in a row, so it is reproducible and not random.

### 3.4 Frame generation / upscaling
- `FSR 3 frame generation: amd_fidelityfx_framegeneration_dx12.dll is missing; it stays off`. FSR 3 is off because the DLL is missing. DLSS frame generation is available on this GPU, so this is harmless here.
- `a host DLL outside the host policy: refused dll="amd_fidelityfx_upscaler_xbox.dll"`. The title's FidelityFX imports (`ffxCreateContext`, `ffxDispatch`, ...) are redirected to DLSS, which works as designed.
- Streamline warnings (counts are for all 10 logs together, unless a run is named):
  - `Frame rate over 100ms, reseting frame timer` (36 times). These are frame-time spikes, and each one resets the frame generation timing.
  - `getOptimalSettings returns invalid size (0 x 0)` (2 times in total, once each in runs 9 and 10). The DLSS mode or output size was not valid at that moment.
  - `Invalid backbuffer resource extent (0 x 0)`, reset to 1920 x 1080 (2 times in total, once each in runs 9 and 10).
- The Streamline message reports a 1920 x 1080 backbuffer although `--res 1440` was requested. This needs checking. It may only be the internal Series S size or the menu setting (`VICTORY_MENU_S_RES=1080`).

### 3.5 Memory and textures (counts are for all 10 logs together, unless a run is named)
- `host memory pressure: limiting texture prefetch and idle upload storage` (4 times in total: once each in runs 3, 8, 9 and 10). Example from run 10: frame 4086, `physical_free_mib=13851`, `available_commit_mib=3843`. The commit headroom was low, so prefetching was limited.
- `a texture picked by index changed after its upload ... uploaded again` (220 log lines: 20 in run 9 and 200 in run 10). The game logs only the first 200 of these per run and then every 1000th, so the real number of re-uploads is higher and not known. By the end of run 10 about 824,000 texture uploads (about 58 GB in total) were recorded, which is heavy CPU/PCIe traffic.
- `a texture copied back could not be tiled (Unsupported mip=0 slice=0)` (2 times in total, once each in runs 9 and 10).
- `constant buffer not 256-byte aligned on the host` (2 times in total, once each in runs 9 and 10).
- `host view heap capped ...; views past it read a null slot` (10 times in total, once in every run). Views beyond the cap read a null descriptor, which can cause visual glitches.
- At shutdown: `method not implemented object="command queue" slot=0xb8`. This happens while the window closes and looks harmless.

### 3.6 Performance (run 10, 168 FPS-line samples)
- Average about 21 FPS, minimum 13.8, maximum 30.9. 86 samples were at 10-19 FPS, 56 at 20-29 FPS and 26 at 30+ FPS.
- At the beginning (about 10 draws/frame) the game held a steady 30.0 FPS (33.3 ms), the frame cap of the Series S profile (`VICTORY_FRAME_INTERVAL_US=33333`).
- In the heavy scene at the end: about 7,600 draws/frame, 17-18 FPS (55-57 ms/frame). About 32-36 ms per frame is spent "preparing" on the CPU (buffer copies 12-20 ms, up to 96 MB per frame), while the GPU time is only about 1.4-1.7 ms. The bottleneck is therefore the CPU-side translation and copying, not the GPU.

## 4. Summary

1. The emulation starts and reaches the game's rendering on an RTX 4070 SUPER, and DLSS/Streamline initialise correctly.
2. Six of the ten runs crashed in the title about 6 s after the start. The cause is not in the play logs.
3. The longest run (about 14.5 min) was stable without a crash, but the performance was low: about 21 FPS on average and 17-18 FPS in the heavy scene. CPU-side preparation and texture re-uploads are the bottleneck.
4. Missing features: ray-tracing passes, some wave-intrinsic compute shaders, some pipeline-creation methods, and FSR 3 frame generation (DLL missing).
5. Suggested next steps:
   - Collect `crashes.log` and the `.crash.log` files for runs 1, 2 and 4-7.
   - Check why the Streamline backbuffer is 1920 x 1080 with `--res 1440`.
   - Optionally run `victory.exe get-fsr` to download the FSR 3 DLLs.
   - Investigate the repeated texture re-uploads and the CPU copy cost.

- Runs 3, 8, 9 and 10 did not crash. Their logs do not show why. Possible reasons are the different DLSS mode, the Series X/S profile, or the pipeline/warm-up cache built by the earlier runs. This is only a guess.

### 3.2 Unsupported shaders and pipelines
- `shader does not translate; its pipelines' draws are dropped` (20 times in total): a compute shader needs a wave-intrinsic lowering that is not supported. Draws that use these pipelines are skipped, which can cause missing effects.
- `a dispatch without a host pipeline dropped` (2 times).
- `a pipeline creation method that is not implemented: the title goes without this pipeline` (many, mostly at startup, slots 0x1c8 and 0x218).
- In the last frames of run 10, "dropped 131-208 without a host pipeline" per frame, and about 760-810 indirect draws were left out. The log says these are "ray-tracing passes without the structure builder", so ray tracing is not supported.

### 3.3 CPU instruction emulation
- The title uses AMD-specific instructions that this CPU lacks: `Monitorx`, `Mwaitx`, `ClzeroLoop`, `Insertq`. They are emulated, and each is logged once per run. This is informational, but it can cost some performance.
