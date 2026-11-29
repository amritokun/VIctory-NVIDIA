# VIctory (GTA VI Xbox → PC) — Handoff

Last updated: 2026-11-29 01:05 IST. Owner: Aryan (PC: RTX 5070 12 GB, 16-thread CPU, Windows 11, 1080p monitor + secondary monitor).

Any AI agent continuing this work: read this whole file first, then "Next steps".

---

## Rules for the next agent (read first)

1. **The game dump is Aryan's own retail copy.** `D:\GTA6.Xbox.v1.0.2.1-CYBERLEEK` was dumped from his own Xbox. "CYBERLEEK" is his **Xbox gamertag**, not a piracy group. Never flag it as piracy.
2. **Say so before closing or relaunching his game.** He has lost progress to unannounced restarts. One line ("restarting the game now to test X") is enough.
3. **Keep tool calls short** (under ~60 s). He interrupts long blocking calls. Run builds in a detached window and poll the log.
4. **Never overwrite his working build** until a change is tested: build into a separate `CARGO_TARGET_DIR` and work on a git branch.
5. **Update this file after every completed task.** He asked for this explicitly. Then tell him the path.
6. Windows PowerShell 5.1 shows native stderr as red error records. Pipe through `ForEach-Object { "$_" }` before `Tee-Object`.

---

## Directories

| Path | What it is | State |
|---|---|---|
| `D:\GTA6.Xbox.v1.0.2.1-CYBERLEEK` | The game: his own Xbox dump, v1.0.2.1 (`game_scarlett_master.exe`, `shaders.rpf`) | Read-only input |
| **`C:\Users\Aryan\VIctory-NVIDIA`** | **ACTIVE emulator.** Clone of `trustno1-coder/VIctory-NVIDIA`, `main` at `9300875`, clean. Built `target\release\victory.exe` (2026-11-29 00:32) is the build he currently plays | **Work here** |
| `github.com/Aryansingh0783/VIctory-NVIDIA` | His GitHub fork, at `32ecacf`. That commit is not in the local clone's history | Reference |
| `C:\Users\Aryan\VIctory-NVIDIA\victory-settings.txt` | F1-menu settings, applied over the play settings at every start (`KEY=value`; an empty value unsets) | Edit for A/B tests |
| `%LOCALAPPDATA%\victory\logs\` | Play logs `victory-nvidia-<date>-<time>.log`. The first `# console=... switches:` line lists every active `VICTORY_*` switch | Read after each run |
| `%LOCALAPPDATA%\victory\` | Caches (translated images/shaders), saves, NVIDIA/AMD DLLs, `bindings.ini` copy for mouse and keyboard | — |
| `%LOCALAPPDATA%\VIctory\data\7952987A\crashes.log` and `...\temp\*.crash.log` | Crash logs | — |
| `C:\Users\Aryan\SlaktarnVI` | Older fork (Slaktarn700/SlaktarnVI). Branch `aryan-rtx5070`, commit `09576f9` plus uncommitted launcher edits. Launcher `play-rtx5070.ps1` (`-SeriesX`, `-RayTracing`, `-GpuTiming`, `-Skip <hash>`, `-Scale`, `-Upscaler`), per-run logs in `logs\` | **Parked** (see below) |
| `D:\victory-personal`, `D:\cool_fox`, `C:\Users\Aryan\VIctory-Belobug-AMD`, `D:\VIctory-Belobug-AMD`, `C:\Users\Aryan\VIctory-7900XTX`, `C:\Users\Aryan\victory-leafy` | Earlier forks he tried and abandoned (worse results) | Ignore |
| `D:\victory-capture` | Frame capture from SlaktarnVI (replay hangs on it) | Ignore |

---

## How to build and run (VIctory-NVIDIA)

- **Play the current build:** double-click `C:\Users\Aryan\VIctory-NVIDIA\Play-VIctory.cmd` (or `target\release\victory.exe`). **F1** opens the in-game menu: console (Series S/X), resolution, DLSS mode, frame-gen type and multiplier, mouse and keyboard, key bindings.
- **His current settings:** Series X, DLSS Quality, DLSS frame generation 6x (MFG), mouse and keyboard on, render 1080 → output 1440 (`VICTORY_MENU_RES=1080to1440`).
- **Build without touching his exe:**
  ```powershell
  cd C:\Users\Aryan\VIctory-NVIDIA
  git switch -c aryan-work   # once
  $env:CARGO_TARGET_DIR='C:\Users\Aryan\VIctory-NVIDIA\target-dev'
  cargo build --release -p victory
  ```
  The toolchain is pinned in `rust-toolchain.toml` (1.98.1, msvc).
- **Read a log:** take the newest file in `%LOCALAPPDATA%\victory\logs`, strip ANSI codes, then count `ERROR`/`WARN` lines and group them by message.

---

## Status: what works and what doesn't (VIctory-NVIDIA, Series X, 2026-11-29)

From his two screen recordings (`Screen_Recording_2026-11-29_004055`, `_004922`) and log `victory-nvidia-20261129-004438.log`:

**Works**
- The game runs from the intro through the Gone Fishing boat mission.
- Picture looks correct for the most part: water, sky, characters and the HUD.
- DLSS plus DLSS MFG work.
- Base frame rate on the boat is about **19–25 FPS** (the on-screen counter shows `FPS` and `FG`). He reports 29–30 elsewhere. Shown frame rate with frame generation is 55–75.
- 0 errors in the log.

**Broken**
1. **Black objects that stay black for several seconds.**
   - Examples: the roadside dolphin sign, the beach umbrellas and buildings in the "Just Like Paradise" montage (about 40–50 s into the recording), a car interior, a bench.
   - The shapes are right but fully black.
   - It is **not** late textures: the log's `VICTORY_SHOW_AFTER` stand-in waits at most 2 frames.
   - Leading hypothesis: depth is drawn (`VICTORY_EARLY_DEPTH=1`) while the object's material pass is dropped. The log shows `a pipeline creation method that is not implemented: the title goes without this pipeline slot=0x1c8` 16×, and `slot=0x218` 13×.
   - Other suspects: `VICTORY_THIN=1`, `VICTORY_JOIN_PARTS=8`, `VICTORY_LEAVE_OUT=02384a60fda6f2d0,731a39171b568298`.
2. **Ray tracing.**
   - It is off in this fork by design. Lighting comes from a stand-in estimate (`VICTORY_AMBIENT=0.8`, `VICTORY_AMBIENT_AIR=1.5`).
   - `VICTORY_BVH_BUILDER=1` (F1, RAY TRACING) turns it on. The fork's own README says it runs at about 3 FPS with a broken picture on this base. This is a large engineering problem, not a setting.
3. **Mouse and keyboard.**
   - `VICTORY_MNK=1` (`crates\victory-hle\src\modules\mnk.rs`, `bindings.ini`) emulates an Xbox pad.
   - W/S always move the left stick, so in a vehicle you can't accelerate with W. Acceleration is on Mouse1 (RT), which fires on foot.
   - No mouse wheel.
   - The mapping does not follow GTA V's PC layout.
4. **Minor:** 56× `a texture picked by index changed after its upload with nothing to tell of it`, and an occasional host memory pressure warning.

---

## Findings from earlier work (SlaktarnVI, 2026-11-27) that still apply

- NVIDIA runs 32-lane waves only, so the console's wave64 shaders are emulated. Three water volumetrics shaders (`5dc3b25986622949`, `6f225b641c5b0708`, `926c46bab3b86bd6`) are refused (E_INVALIDARG). The cause is `a wave reduction where not every lane runs is not supported` in the wave64→wave32 split.
- **GPU timing on the boat, Series X, ray tracing off:** about 98 ms of card time per frame.

  | Hash | Pass | Time per frame |
  |---|---|---|
  | `6d7fe7745ab9c6d8` | sr_tracing (reflection rays) | 11.4 ms |
  | `f22a76fcb967ee59` | `CS_ScreenProbes_TraceRays` | 10.8 ms (22 ms in cutscenes) |
  | `3592426e3e9142d8` | `GatherVBuffer` | 10.3 ms |
  | `14264103296aa43a` | light probes | 6.7 ms |
  | `smh_sim*` | hair | 3.5–13 ms in close-ups |

  With ray tracing off, both ray passes trace an empty scene. Skipping them (together) crashed SlaktarnVI. Skipping `f22a...` alone is untested.
- Belobug's `PORT_CBV` / `PORT_CONSTANTS` break constant data on NVIDIA (exploding hair, dark ground). Keep them at 0.
- **SlaktarnVI Series X crash, reproducible on the boat:** a null `memcpy` (`VCRUNTIME140+0x1c45a`) called from `valhalla.exe+0x62d575`. That build has no symbols. A build with symbols (`CARGO_PROFILE_DIAG_DEBUG=line-tables-only`) is in `target\diag`, but the crash has not been reproduced with it. **Parked.**
- SlaktarnVI Series X with ray tracing: magenta and green indirect-light blotches. Series S with ray tracing looked correct. **Parked.**

---

## GitHub

- `C:\Users\Aryan\SlaktarnVI` branch `aryan-rtx5070` is committed locally. The push waits for him to run `gh auth login` (plan: a new private repo).
- VIctory-NVIDIA work will be committed to a local branch `aryan-work`.

---

## Next steps (in order)

1. **Mouse and keyboard with GTA V's PC layout.**
   - Extend `mnk.rs` and `bindings.ini`; don't rewrite them.
   - Add a vehicle mode: W/S → RT/LT, Space → handbrake. Toggle it with F (enter/exit) plus a manual key, and show the mode on screen.
   - Add the mouse wheel → weapon switch (needs raw input or a window hook).
   - Take the button meanings from the game's own prompts: RT accelerate, LT brake/reverse, A held = sharper turn, d-pad = camera options.
   - Check `ItsMK1/VIctory-MnK-patches` first.
   - Extend the unit tests.
2. **Black objects A/B test.**
   - Add `VICTORY_EARLY_DEPTH=0` to `victory-settings.txt` and confirm it in the new log's switches line.
   - Replay the montage.
   - If the black shapes vanish or go see-through, implement device method `0x1c8` (see `crates\victory-gpu\src\device.rs`, `unknown_pipeline`).
   - Otherwise A/B `VICTORY_THIN=0` / `VICTORY_JOIN_PARTS=0`, then `VICTORY_LEAVE_OUT`.
   - First: `git log --grep=black` and grep `docs\` for known fixes.
3. **Base FPS 30 → 40.**
   - First find out whether the card or the CPU is the limit: read GPU 3D-engine utilisation for the game's process on the boat.
   - If it's the card: output 1080p instead of 1440p (his monitor is 1080p), then per-pass GPU timing.
   - If it's the CPU: the fork's per-pass CPU statistics in the log.
4. **Ray tracing:** long-term only.

---

## Update 2026-11-29 01:35 IST (task: upstream update + mouse and keyboard)

- `C:\Users\Aryan\VIctory-NVIDIA`: branch `aryan-work`. Fast-forwarded from `9300875` to upstream `32ecacf` (268 newer commits, including `VICTORY_RT_SKIP_DEAD`, `VICTORY_BVH_NO_HIT`, `VICTORY_RT_SKIP_GATHER_COPY`, DXIL optimiser, purple-plants fix). Then commit `0745032`: GTA V-style mouse and keyboard.
  - `crates\victory-hle\src\modules\mnk.rs`: on-foot and `Vehicle.<output>` bindings; `VehicleEnter=F` and `VehicleToggle=CapsLock` flip the set; mouse wheel as keys `WheelUp`/`WheelDown`; more key names; 5 unit tests pass (`cargo test --release -p victory-hle mnk`).
  - `crates\victory-hle\src\modules\lifecycle.rs`: `WM_MOUSEWHEEL` is fed to the bindings.
  - `victory_gpu::toast()` plus `panel::Toast`: a 2-second line at the top of the picture.
  - `bindings.ini`: GTA V PC layout. `scripts\play-foxhound.ps1` now sets `VICTORY_MNK_BINDINGS` (before, it never did, so the bindings were never read and the keyboard fell back to the basic stand-in pad).
- **Build:** `CARGO_TARGET_DIR=target-dev`. The new exe was copied to `target\release\victory.exe`. The old one is `target\release\victory-9300875-backup.exe`; copy it back to undo.
- `%LOCALAPPDATA%\victory\bindings.ini` written from the new `bindings.ini`.
- `victory-settings.txt` test lines (backup: `victory-settings.backup-20261129.txt`):
  - `VICTORY_EARLY_DEPTH=0`: black-objects test.
  - `VICTORY_RT_SKIP_DEAD=1`, `VICTORY_BVH_NO_HIT=1`, `VICTORY_RT_SKIP_GATHER_COPY=1`: speed test.
- **Waiting on Aryan's test run:** base `FPS:` on the boat (before: 19-25 with DLSS frame generation 6x); whether the dolphin sign and the beach umbrellas are still black; how the controls feel. The first run re-translates shaders, so it stutters.

## Update 2026-11-29 02:07 IST (results of the speed test; switch to Series S with ray tracing)

- **Test run** (Series X, DLSS Quality, frame generation 6x, the three RT-skip switches plus `EARLY_DEPTH=0`): base FPS on the boat was 19-23, **no gain**.
  - The log showed about 735 RT dispatches a frame left out, the graphics card 3D engine about **91% busy** (the card is the limit), and the output at 2560x1440 with the scene at 1706x960.
  - **Regressions:** the boat wake turned dark instead of white, and there were black blocky patches on the water.
  - Aryan was unhappy with the graphics.
- **Reverted:** `victory-settings.txt` restored from `victory-settings.backup-20261129.txt`. The test version is saved as `logs-claude\victory-settings.tests-20261129.txt`.
- **At Aryan's request:** `VICTORY_MENU_CONSOLE=series-s` and `VICTORY_BVH_BUILDER=1` (ray tracing on). Game relaunched with `play-claude.ps1` at 02:07.
- **Still in place:** the new exe (upstream `32ecacf` plus the mouse and keyboard work). If the graphics are still worse than before, copy `target\release\victory-9300875-backup.exe` over `victory.exe`.
- **Next speed levers** (the card is the limit): DLSS Performance; frame generation 4x instead of 6x; Series S (true 1080p output).

## Update 2026-11-29 02:45 IST (original build plus mouse and keyboard; speed settings)

- Aryan reported too much artifacting on the new upstream build `32ecacf`, and with ray tracing on.
- **Back on the original base `9300875`:** branch `aryan-old-mnk`, commit `7dddd73`. It adds **only** the mouse-and-keyboard patch (`logs-claude\mnk-old.patch`: `mnk.rs`, the `WM_MOUSEWHEEL` hook in `lifecycle.rs`, the toast in `victory-gpu`, `bindings.ini`, the bindings line in `play-foxhound.ps1`). No rendering code changed.
  - Built in `target-old`; tests pass (5/5). Copied to `target\release\victory.exe`.
  - Builds kept: `victory-9300875-backup.exe` (original, without mouse and keyboard) and `victory-claude-mnk.exe` (upstream `32ecacf` plus mouse and keyboard).
- The upstream `32ecacf` work is on branch `aryan-work` (commit `0745032`). **Don't use it until the artifacts are understood.**
- **Settings now:**
  - Series S, ray tracing off.
  - `VICTORY_MENU_FRAMEGEN=4` (was 6).
  - `VICTORY_MENU_DLSS=balanced` (was quality, scene 626p).
  - Launched at 02:43 via `scripts\play-foxhound.ps1 -Exe <dump> -Build release`. The log confirms the bindings were read.
- **Waiting on:** Aryan's base FPS on the boat, and what still looks broken.

## Update 2026-11-29 02:50 IST (back to before, plus mouse and keyboard only)

- At Aryan's request, everything is as it was before 2026-11-29 except the mouse and keyboard.
  - `victory-settings.txt` restored from `victory-settings.backup-20261129.txt`: Series X, DLSS Quality, frame generation 6x, 1080to1440, ray tracing off.
  - Exe: `9300875` plus the mouse-and-keyboard patch (commit `7dddd73`, branch `aryan-old-mnk`).
- Game relaunched at 02:49. The log confirms those settings and that the bindings were read.
- **Don't change graphics settings or rendering code without asking him first.**

---

## Update 2026-11-29 22:30 IST: ACTIVE BUILD CHANGED (read this first)

- **Aryan now plays the official release `v2026.11.29.01`** (upstream `trustno1-coder/VIctory-NVIDIA` commit `829188e9`), extracted into the game folder: `D:\GTA6.Xbox.v1.0.2.1-CYBERLEEK\victory.exe` (15,784,448 bytes, 2026-11-29 15:31).
  - **Never overwrite that exe.** `C:\Users\Aryan\VIctory-NVIDIA` (branches `aryan-work`, `aryan-old-mnk`) is no longer in use.
- **Release files:**
  - Settings: `%LOCALAPPDATA%\victory\victory-settings.txt` (F1 menu).
  - Logs: `%LOCALAPPDATA%\victory\logs\victory-nvidia-play-*.log`.
  - Keys: `%LOCALAPPDATA%\victory\bindings.ini`.
  - A one-off test switch: `victory.exe play <game exe> --set VICTORY_X=1`. It doesn't touch the settings file.
- **Bindings fix (22:25):** my vehicle-mode `bindings.ini` (`Vehicle.*`, `VehicleEnter` lines) is rejected by the release's parser, which turns mouse and keyboard off. Replaced it with a release-compatible GTA V layout (`bindings.release.ini`, copied to `bindings.ini`). Mine is saved as `bindings.claude-vehicle.ini`. The release has no vehicle key set: in vehicles Mouse1 = gas, Mouse2 = brake.
- **PC:** Ryzen 7 9800X3D (8C/16T, 96 MB L3), 32 GB DDR5-5600, RTX 5070 12 GB, Ultimate Performance power plan. That's the **same CPU and GPU as the release author's test PC**, but with 32 GB of RAM instead of 64.
- **Measured from Aryan's logs today (median base FPS, short runs, scenes vary):**

  | Settings | Base FPS | Preparing |
  |---|---|---|
  | Series X, DLSS Quality, 1440p, frame generation off | **24.2** | 25 ms |
  | Series X, DLSS Quality, 1080to1440, frame generation 3x | 15.7-19.2 | 31-38 ms |

  The README's reference is 26-30 FPS on the same CPU and GPU, frame generation off, opening rooms. So **frame generation costs a lot of base FPS here**. The 3x runs also logged "out of VRAM" and host memory pressure (3 GB free of 32).
- **Roadmap = `docs/unified-memory-audit.md`** in the repo (U0 measure, U1 card steps, U3 `VICTORY_WC_BAR`/`VICTORY_WINDOWS_BAR_MB`, 4.3 per-list summaries). Don't promise frame rates: section 10.4 found that more threads don't help the per-submission work, and lazy copy-back alone didn't help in other projects.
  - Switch-only A/B candidates in this release: `VICTORY_WINDOWS_BAR_MB=4096` (the author measured 32 ms instead of 36 a frame) and `VICTORY_WC_BAR=1`. Run each only where VRAM fits, and check the picture, including a cutscene.
  - **Avoid:** `VICTORY_INPLACE`; lowering `VICTORY_WC_NO_BACK_MIN_KB` (black cutscenes).
- **Rule: ask Aryan before changing any graphics setting or launching test builds.**

## Update 2026-11-29 23:00 IST: deep-work session (release base 829188e9)

- **Dev tree:** `C:\Users\Aryan\victory-dev` (git worktree of `C:\Users\Aryan\VIctory-NVIDIA`, branch `claude-dev`, from `829188e9`). `CARGO_TARGET_DIR` is `victory-dev\target`.
  - `70a267fe`: GTA V keys on the stand-in pad (`VICTORY_KEYS=gtav`, seat-aware: driver W/S = RT/LT). 85/85 gameinput tests pass.
    - Note: with `VICTORY_MNK=1` the release uses native mouse, and `bindings.ini` is ignored unless `VICTORY_NATIVE_MOUSE=0`.
  - `5334d990`: the diagnostics build compiles again (`crate::host::timing()`, `mb` in copystat).
  - `ae22e88a`: new log line "the frame line's copies per frame, by kind", plus `VICTORY_SKIP_AHEAD_SNAP` (off).
  - victory-gpu tests: 914 passed. Two fail in release (`device_slots_are_where_the_console_puts_them`, `newer_list_slots_are_where_the_console_puts_them`); they look unrelated, probably function folding in release, and still need confirming on base.
- **Builds:** `victory-dev\claude\builds\victory-dev.exe` (all three commits) and `victory-diag.exe` (keys + diag fix).
- **Test kit:** `victory-dev\claude\ab-test.ps1` (backs up and restores `victory-settings.txt`), `ab-report.ps1` and `TEST-PLAN.md`.
  - Variants: A (frame generation 2x, DLSS Quality), B (+`WC_BAR=1`), C (+`WINDOWS_BAR_MB=1024`), D (frame generation off), E (+`FLUSH_SIFT`, `FRONT_SIFT`, `NEW_BATCH`).
  - Options: `-Look L1`/`L2` (`AMBIENT_ONCE` etc.), `-Dev`, `-Diag`.
- **Gameplay profile** of the submitting thread (release log `115722`):
  - 50-65 ms of work per frame.
  - Refreshes 15-17 ms: about 9,100 a frame, about 85% "known to copy nothing".
  - "For copies in the card's memory" 7.6-16 ms.
  - "Heaps' records and sweep" spikes of up to 12 ms.
  - The card is idle behind us about 21 ms a frame.
- **Background agents are working on:**
  - the no-op refresh cost (`/home/claude/out/refresh-cost.*`);
  - card copies and heap records (`/home/claude/out/card-copies.*`).
- **Notes from the investigations** (in the cloud workspace, `/home/claude/out`): `black-objects.md`, `raytracing.md`, `copy-cost.md`.
  - Black objects: about 120-200 draws a frame are dropped in gameplay with 0 pipeline failures. Only the diagnostics build names the reason, so a `-Diag` run is needed.
  - Ray tracing: weeks of work (32-lane builder/traversal, structure races, CPU cost).
