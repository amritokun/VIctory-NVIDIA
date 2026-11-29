# VIctory-NVIDIA — experimental fork (EN)

> This is an **experimental fork** of [VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA).
> Versão em português: [README.md](README.md).

## What it is

A recompiler and compatibility layer that tries to run, on NVIDIA cards over
Direct3D 12 on Windows, an Xbox Series title by translating its GPU programs.
**It is not a full emulator, it is not official, and it has no relation to the
game's publisher.**

- **Upstream and origin:** [trustno1-coder/VIctory-NVIDIA](https://github.com/trustno1-coder/VIctory-NVIDIA),
  derived from foxhound, VIctory (Marvisak) and other forks listed in [CREDITS.md](CREDITS.md).
- **License:** GPL-3.0-or-later, as upstream. See [LICENSE](LICENSE).
- **Authorship history:** kept. Upstream work is not attributed to this fork.

## What this repository does NOT contain

- No game files: executables, containers, extracted assets, extracted shaders or dumps.
- No proprietary SDK, key, token or vendor DLL (NVIDIA DLSS/Streamline, AMD FidelityFX).
- No profile with personal paths: only templates with placeholders (`profiles/*.example.json`).

To run anything you must obtain the title **by your own lawful means** (your own
dump) and supply the files locally. This project does not distribute, point to or
help obtain protected content.

## Current state (honest)

- **Measured baseline:** median **29.3 FPS** on one test scene (diagnostic run
  `r-20261128-210000`, warm cache, 3,878 frames, build identity verified). It is a
  measurement on one machine, not a benchmark, and not console fidelity.
- **Rendering still incomplete:** telemetry shows dropped draws. Part of them come
  from four wave64 shader pipelines the translator still refuses.
- **Current LDS synchronisation gap:** to translate a wave64 program as two host
  wave32s, the two halves must order LDS accesses within the same group. That
  ordering proof fails for groups over 32 threads with writes inside per-lane
  branches. A semantic decision is pending (group barrier *versus* exchange-based ordering).
- **Ray tracing blocked:** the BVH builder is experimental and the translation of
  the programs that walk the structures is incomplete. It is off by default (`VICTORY_BVH_BUILDER`).
- **No complete support, no working RT, no console fidelity.**

## Progress (bars)

Percentages are estimated progress from our tests; they are not a benchmark.

| Achievement | Progress |
|---|---|
| Clean upstream build, reproducible | ██████████ 100% |
| BASIC diagnostics and run identity (PASS) | ██████████ 100% |
| Pipeline cache (no pipeline built during the scene once the book is loaded) | █████████░ 90% |
| Standing FPS with a warm cache (27 to 32 measured) | █████████░ 90% |
| Moving FPS above 30 (22 to 26 measured) | ████████░░ 75% |
| Per-pass GPU measurement (build ready, test pending) | █████░░░░░ 50% |
| Comparison with upstream commits (in progress) | ██░░░░░░░░ 25% |
| Scene free of flicker and broken textures | █░░░░░░░░░ 10% |
| Priority Wave64 shaders translated | █░░░░░░░░░ 10% |
| Ray tracing enabled | ░░░░░░░░░░ 5% |
## Our work

Legend: **UPSTREAM** = existed upstream · **ADAPTED** = modified upstream ·
**IMPLEMENTED IN THIS FORK** = new here · **PLANNED** = not done yet.

| Area | Status | Where |
| --- | --- | --- |
| Translation, runtime, Direct3D 12, loader | UPSTREAM | `crates/` (base) |
| Victory Diagnostics telemetry (BASIC level) | IMPLEMENTED IN THIS FORK | `crates/victory-gpu/src/diag.rs` (feature `diagnostics`) |
| Diagnostics hooks in draw/dispatch path | ADAPTED | `draw.rs`, `pipeline.rs`, `pipeline/make.rs`, `host.rs` |
| Headless Workbench (launcher core, no UI) | IMPLEMENTED IN THIS FORK | `launcher/core/` |
| JSON schemas for profiles and reports | IMPLEMENTED IN THIS FORK | `launcher/schemas/` |
| wave64 lowering tests (incl. ignored offline probe) | IMPLEMENTED IN THIS FORK | `crates/victory-shader/src/emit/wave64_tests.rs` |
| wave64 split into two wave32 with cross-half exchange | UPSTREAM (partial) | `crates/victory-shader/src/emit/lower.rs` |
| LDS synchronisation between two wave32s | PLANNED | — |
| Bilingual documentation and publication policy | IMPLEMENTED IN THIS FORK | `README*.md`, `docs/` |
| Working ray tracing | PLANNED | blocked |

## How to build

Requirements: Windows 10/11 x64, Rust `1.98.1` (pinned in `rust-toolchain.toml`) and
Visual Studio Build Tools with C++.

```powershell
cargo build --release -p victory
```

The executable is `target\release\victory.exe`.

## How to run the tests (no game needed)

```powershell
cargo test -p victory-shader wave64
cargo test -p victory-gpu --features diagnostics
cargo test -p victory-launcher-core
```

The offline translation probe (ignored by default) translates a container **that you
supply** and prints the wave64 refusal reason. It does not run the game:

```powershell
$env:WAVE_PROBE = "<path-to-your-container>"; $env:VICTORY_WAVE_WHY = "1"
cargo test -p victory-shader wave_probe -- --ignored --nocapture
```

## Diagnostics and Workbench

- **Victory Diagnostics (BASIC):** counters and one `telemetry.jsonl` per session, with
  build identity (SHA-256), configuration hashes and draw accounting. See [docs/DIAGNOSTICS.md](docs/DIAGNOSTICS.md).
- **Headless Workbench:** prepares a run in an exclusive folder, writes a manifest,
  inspects the cache (read-only), reconciles the effective environment and writes reports.
  No UI. See [docs/FORK-ARCHITECTURE.md](docs/FORK-ARCHITECTURE.md).

## What changed after the fork (honest record)

This section records what was **actually tested**, in the order it happened, with
the numbers and the limits of each measurement. It is not a controlled benchmark:
there were several runs, some with different binaries and configurations. When a
comparison is not clean, we say so.

**Machine:** NVIDIA GeForce RTX 5070 Ti (16 GB), driver 621.40, Windows 11 (build 10.0.26300). The numbers come from one machine and should not be treated as reference values.

### Measured timeline

| # | Scenario | Measured result | What it means |
| --- | --- | --- | --- |
| 1 | Menu, 150 s, no pipeline cache | ~30 FPS, 13 draws/frame | Menu only. **Not comparable** to a scene. |
| 2 | Scene, cold cache (first run) | median **1.5 FPS** (0.9–1.9); 450–760 pipelines compiled *during* play; 1,250–2,700 draws dropped per frame | The bottleneck was compiling pipelines during play. |
| 3 | Same scene with the pipeline book (`VICTORY_PIPELINE_BOOK=1`) | median **7.9 FPS** (12 samples); 0 pipelines compiled during play | 1.5 → 7.9 FPS from the cache alone. It confirmed that the first-run drop was a cold cache, not the code. |
| 4 | A/B of `VICTORY_LEAVE_OUT` (launcher default × empty) | **23.7** × **24.8** FPS | Within noise for these samples. Leaving out heat haze and decals did not change the measured FPS in this scene. |
| 5 | Final diagnostic run (identity PASS, accounting PASS) | median **29.3 FPS** over 3,878 frames; warm cache (88,564 known pipelines) | Best recorded measurement, with a verified build. Force-closed after collection. |

### What these measurements do **not** show

- **Not console fidelity.** Rendering is still incomplete: telemetry shows dropped
  draws, and part of them come from four wave64 pipelines the translator still refuses.
- **The numbers do not share one configuration.** Runs 2 to 4 were taken at different
  times, with binaries and variables that changed. Run 5 used the diagnostic profile with
  `VICTORY_LEAVE_OUT` **empty**, that is, without the fidelity cut that the default launcher
  applies to gain FPS.
  screens were excluded from the medians.
- **One scene, one machine.** No second piece of hardware has been tested.

### What was implemented in this fork (tested)

- **Victory Diagnostics (BASIC):** per-session telemetry with build identity
  (SHA-256), configuration hashes and draw accounting. It measures what the translator
  decides; it is not a GPU profiler. Measured cost in a synthetic test: ~30 µs per frame.
- **Headless Workbench:** prepares and reconciles runs, with no UI. Identity
  reconciliation passed (`identity PASS`) in run 5.
- **Tests:** launcher-core 68; wave64 25 (1 offline probe, ignored); gpu with
  diagnostics 628 (44 ignored). All pass on this fork's tree.

### What we tried and that does **not** work yet

- **Four priority wave64 pipelines** are still refused. The translator already splits
  a wave64 program into two wave32 with exchange between the halves, but the LDS
  ordering proof fails when the group has more than 32 threads with writes inside
  per-lane branches. **Current gap:** the synchronisation between the two wave32s
  still needs a decision (group barrier *or* exchange-based ordering). No patch was
  applied in this area; the patch is suspended.
- **Ray tracing:** blocked. The BVH builder is experimental, and the translation of
  the programs that walk the structures is incomplete. Off by default.

### What we changed relative to upstream

- We added Diagnostics and Workbench, bilingual documentation and the tests above.
- We replaced the container identifier labels in the `walls census` diagnostic table
  with neutral labels. **Effect:** that particular diagnostic no longer identifies
  the cull classes; its counters stay at zero. It does not affect translation.
- The original upstream README is preserved unchanged in `docs/upstream/`.
- Upstream still contains container identifiers in other files and in the history
  before this fork. They have not been removed yet (see `CONTRIBUTING.md`).
## Limitations

- Windows only; only NVIDIA has been tested.
- No official support from any vendor.
- Many `VICTORY_*` variables are experimental; several trade fidelity for frame rate.
- The 29.3 FPS measurement does not represent the console experience.

## Contributing

Read [CONTRIBUTING.md](CONTRIBUTING.md) and [SECURITY.md](SECURITY.md). Never send
game files, logs with personal paths or extracted containers.

## License and credits

GPL-3.0-or-later. See [LICENSE](LICENSE) and [CREDITS.md](CREDITS.md).
