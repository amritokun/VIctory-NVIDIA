# tuning-v3: what made a 6-core CPU faster, and how to tune it for yours

This branch is one player's attempt to get more frames out of a weak-ish CPU. It is built on `main` d459907 (28.11), so it does not have the v2026.11.29 releases. Everything below was measured in the game on one PC. Your numbers will differ, so each section says how to check it on your own machine in about 10 minutes.

**The PC:** i5-10400F (6 cores, 12 threads), RTX 4070 12 GB, 32 GB DDR4-2666, Windows 11, Series X mode, 1080p, DLSS Performance, frame generation 2X.

## The result in one table

Standing in the same street, about 10,000 draws a frame:

| Build | ms per frame | Real fps | On screen with FG 2X |
|---|---|---|---|
| Release v2026.11.28.03 | 136–161 | 6–7 | 12–15 |
| `main` d459907 | 132 | 7.5 | ~15 |
| **This branch** (switches below) | **~99** | **~10** | **~20** |

That is about 25 % less time per frame than `main` on this PC. It is not 30 fps yet. Every step below was small, and they added up.

## Where the time goes (and why it matters for you)

On a 6-core CPU the frame is held by the CPU, not the graphics card. Two places matter most:

- **The submitting thread** (`victory-submit`) prepares every submission one after another. If it works 110 ms a frame, the frame cannot be shorter than 110 ms.
- **The translating threads (THIN)** turn the title's command lists into D3D12 calls, in parallel.

The log tells you which one holds your frame. Look for `that thread worked X ms` (the submitting thread) and compare it with your `ms/frame`. If they are close, the submitting thread is your wall.

## The switches that worked

Add them to your launch line as `--set NAME=VALUE`. Each one can be turned off again, and most can be compared inside one run (see "How to check it yourself").

### 1. Constant buffers through root views: `VICTORY_CBV_ROOT=1` (new in this branch)

**What it does.** Most draws read their constants through descriptor tables. Before, such a table had to be built again for almost every draw (about 12,000 a frame here). With this switch the shader translator reads those constants through root views (`t240..t243`). The table then stays the same and is found again instead of rebuilt.

**What it gave here.** Tables built per frame: 12,000 → 6,000. CPU time of the translating threads: 540–557 → 458 ms a frame.

**What it costs you.** The shader cache key changes, so the **first start rebuilds the shader cache** (`--preload`, about 20 minutes here). Run with the same switch from then on.

### 2. Let the card fill those constants: `VICTORY_CBV_CARD` (new, on by default)

**What it does.** Some constants that CBV_ROOT snapshots are written by the game's own compute shaders. The CPU used to wait until the card had finished that work before it could copy them, every frame. Now the card copies them itself, in order, with `VICTORY_CARD_STEPS=2`.

**What it gave here.** A/B inside one run, 16 phases of 20 s: the submitting thread's waits for the card went from 41 → 3 ms a frame, its work from 114 → 90 ms, and **the frame from 120 → 99 ms** (p90 155 → 108 ms). No device lost.

It only matters together with `VICTORY_CBV_ROOT=1`. `VICTORY_CBV_CARD=0` turns it off.

### 3. Translating threads: `VICTORY_THIN_THREADS`

**What it gave here.** 4 → 8 threads: −9.6 ms a frame. 8 → 12: no change.

**Tune it for your CPU.** Start at "logical threads minus 4" and compare it with 2 more and 2 fewer. Past the point where the submitting thread holds the frame, more threads do nothing. To compare inside one run: start `VICTORY_THIN_THREADS=N` with `VICTORY_THIN_ACTIVE=M` (M < N) and `VICTORY_AB=20,VICTORY_THIN_MORE`. The phases then switch between M and N active threads.

### 4. Constants ring in PC memory: `VICTORY_PORT_CONSTANTS=1` (try it, don't assume)

**What it gave here.** The submitting thread −12.8 ms, card copies 12.4 → 7.4 ms. The frame barely moved at the time, because THIN was the wall then.

**Be careful.** Open PR #2923 argues it starves the card over PCIe and should stay off by default. Its author found it worse on a 12 GB card. Results really do depend on the card and the PCIe link. Measure it on yours.

### 5. Smaller wins we kept

| Switch | Here | Note |
|---|---|---|
| `VICTORY_SWEEP_ASIDE=1` | −4 ms | the sweep on a thread of its own |
| `VICTORY_LIST_VIEWS_KEEP=1` | −2 ms | buffer views kept across recordings |
| `VICTORY_GUARDS_SHARD` + `VICTORY_SWEEP_ASYNC` (#1925) | −2.7 ms together | at the edge of noise |
| `VICTORY_SPARE_SCRATCH_MB=512`, `VICTORY_CARD_AWAKE=0` | part of the base set | not measured one by one |

### Our launch line

```
--set VICTORY_THIN_THREADS=8 --set VICTORY_PORT_CONSTANTS=1 --set VICTORY_SPARE_SCRATCH_MB=512
--set VICTORY_CARD_AWAKE=0 --set VICTORY_LIST_VIEWS_KEEP=1 --set VICTORY_SWEEP_ASIDE=1
--set VICTORY_CBV_ROOT=1
```

## What to set for your own machine

| If you have… | Try |
|---|---|
| more cores (8+) | `VICTORY_THIN_THREADS` = logical threads − 4, then A/B ±2 |
| a slow PCIe link or an older board | `VICTORY_PORT_CONSTANTS` off, compare |
| 16 GB of RAM | keep `VICTORY_SPARE_SCRATCH_MB` lower (128–256): it is PC memory kept for reuse |
| Resizable BAR on | `VICTORY_WC_BAR=runs` was worse here; check `VICTORY_WC_BAR=1` yourself |
| an AMD card | CBV_ROOT / CBV_CARD were tested only on NVIDIA: please tell us |

## What did not help here (save yourself the time)

- `VICTORY_GUARD_HOT=50`: **+4.6 ms**, slower. Leave it off.
- `VICTORY_WC_BAR=runs`, `VICTORY_INPLACE=1`, `VICTORY_LIST_VIEWS_TEXTURES=1`: no gain.
- `VICTORY_PAGE_STAMPS=1`, `VICTORY_LAZY_READS=1` (ours), `VICTORY_HEAP_ROUND=64`, `GUARD_REST`, `UNDER_WIDE`, `LAND_ECHO`: noise.
- DLSS Quality instead of Performance: costs card time while the CPU is the wall.
- Frame generation tools on top (MFG Unlocker, Lossless Scaling): poor at ~10 real frames.

## How to check it yourself (about 10 minutes)

The scene changes all the time (5,000 to 11,000 draws), so two separate runs can't be compared. Compare **inside one run** instead:

1. Use a build with diagnostics: `cargo build --profile diag --features diagnostics -p victory`.
2. Start with `--set VICTORY_AB=20,VICTORY_CBV_CARD,VICTORY_LAZY_READS` (any switches that support A/B). Every 20 s the combination changes.
3. Stand somewhere busy for 5–8 minutes.
4. Run `python scripts/ab.py <log>`. It brings every phase to the same number of draws and prints one line for each combination, with its spread.

Treat differences smaller than the spread as noise. Phases under 3,000 draws (menus, loading) are left out.

## Known risks

- `VICTORY_CBV_ROOT=1` means a long first start (shader cache) and a different cache from your other builds.
- Once, textures were black for a few seconds at the start of a run, then loaded. It was not seen again.
- Two tests fail on this branch as on its base: `ambient::raise_opt_in_chroma_scrub…` (an opt-in feature that is off) and `bury_drops_retired_objects_asynchronously` (flaky under load).
- Everything here was measured on one PC. That is exactly why we would love your numbers.

## Help is very welcome

We are moving in small steps, and every honest measurement helps. If you try this on your machine, please post your CPU and card, your `ms/frame` and `that thread worked` before and after, and the `ab.py` lines. Bad results too: they tell us where a switch should stay off. We would be glad to work on the next step together. Right now the submitting thread still works ~90 ms of a ~99 ms frame.

## Thanks

This branch stands on other people's work. Thank you to:

- @trustno1-coder, for the project itself and for keeping it open to experiments like this.
- @101Leafy: #1123, #1713, #1720, #1722, #1728, #1729, #1731, #1735.
- @yeedgrthfgv: #1418 and the sender fixes that came with it. @Biskwit: the card_take and off-line card steps commits in it.
- @steven-seagull27: #1556. @qlfu: #1358. @ballsimulation: #501. @icdmkg2: #1609. @Rafa7046: #1662.
- @mikael-jarvinen: #1014. @Amar-D3V: #1571 (trees at a distance). @paales: #1727 (HDR10).
- @wtry-gta: #1925. @vdkipnis: #1927. @imad7x: #1044 (the lab and measured switches our A/B runs grew from).
- @FIocker: #2062. @OGShotz: #2116. @birdneststream: #2226. @RB-404: #2248.
- skornuta, for the memory stack (skornuta/victory-memory-stack 57fb136, GPL-3.0).

Parts of this work were written with AI assistants (Claude, Codex, Gemini). Every switch was measured in the game.
