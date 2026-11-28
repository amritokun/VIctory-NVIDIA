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