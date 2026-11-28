# Low-VRAM cards and the console memory model

The figures below are hard facts about what a Series S or Series X title
expects from memory, verified against the GDK documentation. They are not
guesses and not measurements borrowed from another fork.

## What the console actually gives a title

| | GPU-optimal | Standard | Total title memory |
|---|---:|---:|---:|
| Series X (advanced) | 10,208 MiB | 3,104 MiB | 13,312 MiB |
| Series S (advanced) | 8,032 MiB | 540 MiB | 8,572 MiB |

These title budgets, the Series S split and the two memory speed ranges are
the GDK's figures, not estimates.

Other properties that matter on a PC:

- The CPU and GPU have **one virtual address space** and graphics allocations
  are 64 KiB paged. Textures can be **partially resident**: 64 KiB tiles via
  tiled resources (`features/graphics/graphics-memory-overview.md`,
  `features/graphics/newfeatures/sfs/why-sf.md`).
- Console memory partitions have **no page file**
  (`features/console/memory/system-memory-details.md`). The budget is a hard
  limit, not a hint that the OS can relieve by paging.
- A title can ask for GPU-optimal or standard memory; `XMEM_GRAPHICS`
  allocations default to GPU-optimal-*preferred* (`xmem.h`, the
  `XMEM_GPU_OPTIMAL_BANDWIDTH_*` flags).
- Coherency is explicit: `PAGE_GRAPHICS_COHERENT`, `PAGE_GRAPHICS_NOCACHE`,
  and cache flushes around cached "garlic" memory
  (`features/graphics/graphics-memory-overview.md`).
- Swap chains are replaced by a small, title-owned pool of displayable
  resources; two buffers are recommended
  (`features/graphics/whitepapers/series-s-optimizations.md`).

A discrete card has none of this: its memory is separate, Windows can page it,
and the layer has to mirror title memory through copies in both directions.
That is why a card with 8 GiB of its own needs different defaults from the
12-16 GiB cards this fork was first measured on.

## What this fork does about it

### Reported console memory (correctness)

`crates/victory-gpu/src/console.rs` used to report Series S as one standard
range of 7,776 MiB with **no GPU-optimal range at all**. That value feeds both
`XMemGetWorkingSetStatistics` (`gpu_optimal_limit`) and the DXGI adapter
description (`DedicatedVideoMemory`) that the title reads at start. A title
that budgets from those fields was told it had no fast memory. Both consoles
now report the verified advanced-configuration figures.

### Automatic small-card profile

`victory.exe` with no launcher still applies a built-in settings table
(`apps/victory/src/play.rs`). It now queries the adapter the game will run on
before starting the title and, for a card of 9 GiB of own memory or less,
adds these **defaults** (the F1 menu and `--set` still override them):

| Setting | Value | Why |
|---|---|---|
| `VICTORY_VRAM_BUDGET_MB` | 85% of the card, at most 7 GiB | Every budget-derived limit scales from this; console-like hard budget |
| `VICTORY_TEXTURE_ROOM_PERCENT` | 80 (70 with frame generation) | Leave room for render targets and copy-back |
| `VICTORY_LEVELS_ON_DEMAND` | 1 | Console-style partial residency: 64 KiB tiles for levels the title actually has |
| `VICTORY_CARD_BUFFERS_MB` | 512 | Cap card copies of title buffers while keeping the 64 KiB minimum |
| `VICTORY_BUFFERS_AHEAD` | 0 | Do not hold 64 KiB buffers made ahead on the card after the scene starts |

On an 8 GiB card the cap is 6,963 MiB. The adapter query is
`victory_hle::streamline::adapter_vram_mb()`; on this machine it reports 8,017 MiB.

Set `VICTORY_LOW_VRAM=0` in `victory-settings.txt` or `--set` to turn the whole
profile off. Individual settings can be overridden the same way.

### Card-sized idle texture pool

`crates/victory-gpu/src/pool.rs` kept 64 empty 64 MiB blocks (4 GiB) whenever
the card was under 85% used. On a small card that is memory held for nothing
while textures wait. It now keeps at most a fifth of the card's budget in
empty blocks (25 blocks, 1.6 GiB, on 8 GiB), with `VICTORY_POOL_SPARES`
(0-64) as an explicit override. Releasing an empty block does not change the
texture room test: the "free bytes inside our blocks" figure loses the same
bytes the system's "used" figure does.

### Speculative uploads respect the card budget

`crates/victory-gpu/src/residency.rs` already throttled uploads when the
PC's commit or physical RAM ran low. It now also throttles them when the card's
texture room line has been reached (`resource::room_lately`), since on a
discrete card those uploads are work thrown away and on console they could
never happen past the budget at all.

### The title's working set is its own memory

`XMemGetWorkingSetStatistics` used to answer `title_used` with the whole
process's commit, which includes the layer's own copies and caches: a title
budgeting its streaming from that figure believed it was far over a limit it
had not reached. It now reports bytes the title actually committed and
mapped from physical pages, split by bandwidth class into `title_used` and
`gpu_optimal_used`. Reservations, releases, decommits and re-mappings are
tracked; the class comes from the XMem bandwidth flags, with `XMEM_GRAPHICS`
alone meaning GPU-optimal-preferred.

## What is still not emulated

- GPU-optimal versus standard allocation *placement* is not routed to
  different heaps. `XMEM_GRAPHICS` allocations get the same host treatment as
  standard ones; the card-side copies are chosen by size in `shadow.rs`.
- Render targets are not aliased in one heap, as the console recommends.
- No sampler-feedback-driven streaming; partial residency uses
  `UpdateTileMappings` on the title's levels.

## How to check it

Build and run the executable directly, as before:

```powershell
cargo build --release --locked -p victory
```

The log named at startup (`Log: ...`) begins with a `switches:` line. Confirm
it contains `VICTORY_LOW_VRAM=1`, `VICTORY_LEVELS_ON_DEMAND=1`,
`VICTORY_VRAM_BUDGET_MB=6963` and `VICTORY_TEXTURE_ROOM_PERCENT=80` on the
RTX 3070. F3 shows GPU and memory use; compare a run with and without the
profile (`VICTORY_LOW_VRAM=0`) on the same scene.

Tests for the new logic:

```powershell
cargo test --release -p victory --locked --bin victory small_cards
cargo test --release -p victory-gpu --locked --lib console::tests
cargo test --release -p victory-gpu --locked --lib residency::tests
cargo test --release -p victory-gpu --locked --lib pool::tests
cargo test --release -p victory-gpu --locked --lib adapter_memory_is_reported_in_mib
cargo test --release -p victory-hle --locked --lib xmem::tests
```
