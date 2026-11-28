# Texture pool off by default on cards with 8 GB or less

## Problem

The launcher (`victory play`) and `scripts\play-foxhound.ps1` start every run with the texture pool on
(`VICTORY_TEXTURE_POOL=1`, `crates/victory-gpu/src/pool.rs`). The pool cuts textures out of 64 MB blocks; the
blocks keep holes that no other texture fits in. On an 8 GB card that is 1 to 1.7 GB of a ~6.7 GB budget, the card
runs out of memory within two minutes, DLSS fails its evaluations, and the device is eventually lost:

- #597: RTX 5060 8 GB, 16 GB RAM, `host GPU failure ... 0x8007000E` after 8.5 minutes with the pool on.
- #196: an RTX 4060 8 GB measured 1.2-1.7 GB of pool holes; its light profile already turned the pool off.
- #604: an RTX 4070 12 GB, 32 GB RAM played 47 minutes with the pool on without trouble.

## Change

- `apps/victory/src/play.rs`: `settings` takes the playing card's own memory (`hardware_adapter`, the same card
  the layer, the warm-up and DLSS use). At 8 GB (`8 << 30` bytes) or less it sets `VICTORY_TEXTURE_POOL=0`, before
  the F1 menu's saved switches and `--set`, so an explicit `VICTORY_TEXTURE_POOL` still wins. Unknown memory or a
  bigger card: the pool stays on, as before.
- `scripts/play-foxhound.ps1`: the same rule, with the card memory read from the display adapters' registry key
  (`HardwareInformation.qwMemorySize`, the largest card); `-More @{VICTORY_TEXTURE_POOL='1'}` still wins.
- `pool.rs` is unchanged: run without the launcher, the pool is still on unless `VICTORY_TEXTURE_POOL=0`.

An RTX 5060 8 GB reports 7895 MB through DXGI and 8546942976 bytes in the registry, both under the threshold;
12 GB cards are well above it.

## Measurements

Same PC (Ryzen 5 9600X, RTX 5060 8 GB, 16 GB RAM, Windows 11), release v2026.11.27.9, same command
`victory play --series-s --dlss quality --framegen 2`, about 8.5 minutes each. Table from
`python -I scripts/bench.py <pool on log> <pool off log>`:

| | pool on (`-013240`) | pool off (`-021001`) |
|---|---|---|
| length (min:s) | 8:25 | 8:26 |
| end | **CRASH** (`0x8007000E`) | closed |
| out of VRAM (first at) | 5397 (1:51) | **0** |
| DLSS failing lines | 354 / 449 | **0** / 433 |
| fps p10 / median / p90 | 3.4 / 15.5 / 22.9 | 3.5 / **17.8** / 25.0 |
| ms/frame mean | 124 | 119 |
| submit thread ms/frame | 70.0 | 64.3 |
| card memory in use MB mean / max | 6497 / 7315 | 5163 / 5878 |
| budget MB mean | 6710 | 6528 |
| free in texture blocks MB mean | 1033 | 0 |
| frame gen: presents on / frames shown per s | 12.8 / 1.5 | 14.2 / 28.0 |
| `VICTORY_TEXTURE_POOL` | 1 | 0 |

With the pool off the card stays 800 MB under its budget, frame generation actually shows its frames, and the
run ends normally.

## Tests

- `cards_of_8_gb_or_less_play_without_the_texture_pool` (`apps/victory/src/play.rs`): 7895 MB and exactly 8 GB
  give `0`; 12 GB and unknown memory keep `1`; `--set VICTORY_TEXTURE_POOL=1` and a saved menu
  `VICTORY_TEXTURE_POOL=1` win over the card's default.
- `cargo test -p victory --bin victory play::`, `cargo build --release --locked --bin victory`,
  `cargo xtask policy`.
- Not played again with this build: the measurements above are the same switch set by hand.

Fixes #597. See #196, #604.
