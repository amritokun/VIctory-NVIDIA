# Low-end PCs: running the game on an average machine

This fork of [VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA) has one
goal: **a playable game on a common PC**, not on an RTX 50 with 64 GB of RAM. Everything
below was measured on the PC described here; anything that was not is marked "not
measured".

> This repository contains **no game files** (no archives, no executable, no extracted
> data). You need your own copy of the Xbox Series dump. Not affiliated with the game's
> publisher or with NVIDIA.

## Where it stands on this PC

| | |
|---|---|
| **Current FPS** | **13.5 fps** average (best run 14.3) with RAM at 3200 MHz and all data patches; 13-19 fps in game depending on where you look |
| **Target** | **30 fps**, playable from start to end |
| **Main blocker** | the CPU (see below), not the GPU |

## What we are working on

The main goal is **more FPS until the game is playable** on this kind of PC. In order:

| # | Work | Status |
|---|---|---|
| 1 | DLSS Performance by default on RTX cards | done, +2.3 fps |
| 2 | Game constants used in place instead of copied every frame | done, +0.7 fps |
| 3 | Launcher with presets, graphics, keys, PC check | done |
| 4 | **Data patching**: change the game's own settings as it loads them | done (layer side) |
| 5 | Fewer NPCs and vehicles simulated in full detail (`lighter-npcs.txt`) | done, +0.7 fps |
| 6 | Shorter draw distance, shadow and reflection distances (`shorter-distance.txt`) | done, +1.5 fps |
| 7 | Fewer sun shadow cascades, lower shadow quality, simpler models in shadows (`lighter-shadows.txt`) | done, +0.9 fps |
| 7b | RAM at its rated speed (XMP on in the BIOS: 2133 -> 3200 MHz) | done, big gain (see below) |
| 7c | Very short draw distance, fewer NPC schedules and cars (`very-short-distance.txt`, `fewer-people.txt`) | measuring |
| 8 | Fewer particles, smoke, distant lights | planned |
| 9 | Hair, cloth and vehicle damage simulation budgets | looking for the files |
| 10 | Ambient NPC and traffic population (the population files are binary, not XML) | research |

Every step is measured against the reference before it is kept; the table and the
changelog at the bottom are updated with each result.

## Test PC

| Part | Model |
|---|---|
| CPU | AMD Ryzen 5 3600 (6 cores / 12 threads) |
| GPU | NVIDIA GeForce RTX 3060 12 GB |
| RAM | 16 GB DDR4 3200 MHz kit (ran at 2133 until XMP was switched on, see below) |
| Drives | SSD for Windows, game on a hard disk |
| OS | Windows 11 |

That is half the RAM the upstream project asks for (32 GB), and a 2019 CPU.

## Measured results

Benchmark scene: the opening cinematic, 180 s, the same frames every run. Every setting is
measured several times, interleaved with the reference, because runs differ by about
Â±0.7 fps.

| Setting | FPS (average) |
|---|---|
| Base, no DLSS | 9.2 |
| DLSS Performance | 11.5 |
| DLSS Performance + constants used in place (`VICTORY_PORT_CONSTANTS`) | **12.2** |
| Windows "High performance" power plan | 12.5 (within the noise, not kept) |

Tried with no measurable gain: layer thread counts, frames ahead, copy queues, DLSS Ultra
Performance, the game's own graphics settings.

### Why the CPU is the wall

A 100 s profile: the game's own code needs about **370 ms of CPU time per frame**, the
layer about 420 ms. On 6 cores, even a free layer would top out around 16-20 fps. So the
only way forward is **giving the game less work**: fewer NPCs simulated in full detail,
shorter draw distance, fewer effects. That is what the data patching below is for.

## Data patching (new)

The game's archives (RPF9 format) have an encrypted table of contents, but their files are
plain zlib streams that the layer inflates itself while loading. So the layer can **change
the XML settings as the game reads them**, without touching the files on disk.

- `VICTORY_DATA_PATCH=<file>`: applies the rules in that file.
- `VICTORY_DATA_DUMP=<folder>`: writes out every settings file the game loads (to find new
  knobs). One run produces about 7,000 of them.

Rule format (one per line; `<tag> := <value>` sets the time-of-day values):

```text
# replace a text with another of the same length, only in the file that holds <context>
DesiredCount value="120" => DesiredCount value="020" @ <CEntityComponentLodManagerData>
# multiply the time-of-day values of a timecycle tag
lod_mult_hd *= 0.6
```

Files shipped in `scripts/data-patch/`:

| File | Effect | Measured |
|---|---|---|
| `lighter-npcs.txt` | about 5x fewer NPCs and vehicles get gestures, facial animation, footsteps, audio and full driving AI | +0.7 fps |
| `shorter-distance.txt` | draw distance x0.6-0.7 (buildings, vehicles, terrain), grass x0.4, sun shadows x0.5, reflections x0.4 | +1.5 fps, about 15% fewer draws |
| `both.txt` | the two above together | **+1.7 fps (+17%)** |
| `lighter-shadows.txt` | 2 sun shadow cascades instead of 4, shadow quality 2, one local light cascade | +0.9 fps measured with two more lines that broke characters (removed, see changelog); being measured again |
| `all.txt` | NPCs + distance + shadows | **13.5 fps** (RAM at 3200) |
| `very-short-distance.txt` | detailed models at 30% of the normal distance, grass x0.2, trees x0.3 | **15.6 fps** (16.9 and 14.3) vs 12.8 for `all.txt` in the same runs, but **not usable**: coarse models next to the camera, late loading, black flicker on a hard disk |
| `shorter-distance-plus.txt` | in between: detailed models at 45%, reflections kept at 40% | next, with picture checks |
| `fewer-people.txt` | NPC schedules start at 40 m instead of 75 m, cars at 20 m, 60 schedules loaded instead of 200 | one run, no clear gain in the opening (few NPCs there); to measure in the open world |

With the RAM at its rated 3200 MHz (XMP on), after a restart, three interleaved runs each:

| Run | Reference | NPCs + distance | + shadows (`all.txt`) |
|---|---|---|---|
| 1 | 12.69 | 12.44 | 13.16 |
| 2 | 11.99 | 12.95 | 13.04 |
| 3 | 12.52 | 12.45 | 14.33 |
| **Average** | **12.40** | **12.61** | **13.51** |

**Tip for any Ryzen PC: switch XMP (or DOCP/EXPO) on in the BIOS.** Many kits run at
2133 MHz out of the box, and on Ryzen the RAM speed also sets the CPU's internal link
speed. Here the reference went from 10.2 to 12.4 fps (the restart helped too, so part of
that +22% is not XMP alone).

Measured on 2026-11-28, two interleaved runs each, same session:

| Run | Reference | NPCs | Distance | Both |
|---|---|---|---|---|
| 1 | 10.03 | 10.79 | 12.14 | 11.96 |
| 2 | 10.31 | 11.02 | 11.14 | 11.81 |
| **Average** | **10.17** | **10.91** | **11.64** | **11.89** |

The reference is lower than the 12.2 above because the PC had been on for a long time
(memory pressure); only runs from the same session are compared.

## Install (without the game)

### 1. Dependencies

1. **Windows 10 or 11**, 64-bit, CPU with AVX2.
2. A recent **NVIDIA driver** (RTX card for DLSS).
3. **Git**: <https://git-scm.com/download/win>
4. **Rust**: <https://rustup.rs> (the right version installs itself, it is pinned in
   `rust-toolchain.toml`).
5. **Visual Studio Build Tools**:
   <https://visualstudio.microsoft.com/visual-cpp-build-tools/>, with "Desktop development
   with C++".
6. **Python 3** (optional, only for the benchmark tools such as `bench-summary.py`).

### 2. Get it and build it

```powershell
git clone <this repository's URL>
cd <repository folder>
.\Get-NVIDIA-DLSS.cmd
cargo build --release -p victory
```

- `Get-NVIDIA-DLSS.cmd` downloads NVIDIA's DLSS files once (about 70 MB) from NVIDIA's own
  GitHub. They are not part of this repository.
- The first build takes a few minutes.
- C: drive nearly full? Run `setx VICTORY_HOME D:\victory` before the first start: caches,
  saves and logs go there.

### 3. Start it

Double-click **`Launcher-LowEnd.cmd`**. The launcher (its interface is in French)
asks once where `game_scarlett_master.exe` (your dump) is, then:

- **Jouer** (Play): a preset suggested for your PC, shader preparation with a real
  percentage, then the game.
- **Graphismes** (Graphics): resolution, frame rate cap, DLSS, particles, mirrors, textures
  on demand.
- **Touches** (Keys): rebindable keyboard (saved to `touches.txt`).
- **Mon PC** (My PC): what the launcher detected and which programs it suggests closing.

The first start of a new version compiles shaders and is slow (3-4 fps). That is expected;
later starts are not.

### 4. Measure it yourself

```powershell
scripts\bench-run.ps1 -Name test -Dlss performance -More @{ VICTORY_PORT_CONSTANTS = '1' }
```

The result is appended to `%LOCALAPPDATA%\victory\logs\bench-results.csv`. Post it with
your specs in an issue: that is how the low-end table gets filled.

## Changelog

- **2026-11-28 (late)**: merged 76 upstream commits (typed buffer format checks, pipeline saving under memory pressure, render target room, mouse and keyboard). Our crash in police chases (GPU device removed, RTX 3060) is being checked against them. Launcher: 15 fps cap option, SSD mirror sized correctly, `Diagnostic-Crash.cmd` for crash reports.
- **2026-11-28 (night)**: very short draw distance measured: +22% but coarse models and late loading on a hard disk, not kept. Next: a middle setting, then measurements in the open world after the prologue (the opening cinematic has few NPCs and little traffic).
- **2026-11-28 (night)**: removed from the shadows patch: simpler models in shadows (characters shadowed themselves: black faces, glowing hands) and minimal hair quality (dark strands). Picture checks before keeping a patch from now on.
- **2026-11-28 (night)**: RAM at 3200 MHz (XMP): reference 12.4 fps; shadows patch +0.9; all patches 13.5 fps average, 14.3 best run. Launcher uses `all.txt`. New: `very-short-distance.txt`, `fewer-people.txt` (being measured).

- **2026-11-28 (evening)**: data patches measured: NPCs +0.7, distance +1.5, both +1.7 fps (+17%). `:=` rule added. Next: shadows patch, then RAM at its rated speed (XMP).
- **2026-11-28**: DLSS Performance and constants used in place kept (12.2 fps), power plan
  tested (no gain), data patching and data dumping added to the layer.

