# tuning-v3: how I got my 6-core PC from 132 to 99 ms a frame

Hi. I play on an i5-10400F, and for me the game was stuck around 7 real fps. For the last few days I've been digging into where the frame goes and trying things. This branch is what came out of it. I'm sharing it because some of it may help people with a similar CPU, and because I'd really like a second pair of eyes on it.

My PC: i5-10400F (6 cores / 12 threads), RTX 4070 12 GB, 32 GB DDR4-2666, Windows 11. In game: Series X mode, 1080p, DLSS Performance, frame generation 2X.

The branch is built on `main` d459907 from 28.11, so the 29.11 releases aren't in it.

## Numbers

Same street, standing still, about 10,000 draws a frame:

| Build | ms per frame | real fps | with FG 2X |
|---|---|---|---|
| v2026.11.28.03 | 136–161 | 6–7 | 12–15 |
| main d459907 | 132 | 7.5 | ~15 |
| this branch | 99 | ~10 | ~20 |

That's still not 30 fps, but it's playable now. All of it was measured on my one PC, so take it as a data point, not a promise.

## What actually holds the frame on a CPU like mine

The card is mostly idle. Two things matter:

- The submitting thread prepares submissions one after another. If it works 110 ms a frame, the frame is at least 110 ms.
- The THIN threads translate the game's command lists into D3D12 calls in parallel.

You can see which one is your wall in the log: compare `that thread worked X ms` with your `ms/frame`. For me they ended up almost equal, so the submitting thread was the thing to fix.

## What helped

### VICTORY_CBV_ROOT=1 (new here)

Most draws read their constants through descriptor tables, and those tables were being rebuilt for almost every draw, about 12,000 a frame for me. With this switch the shader translator reads those constants through root views (`t240..t243`) instead. The table stays the same and gets reused.

For me: 12,000 → 6,000 rebuilt tables a frame, and THIN CPU time went from 540–557 to 458 ms a frame.

Downside: the shader cache key changes, so the first start rebuilds the cache (`--preload`, about 20 minutes for me). After that, always start with the same switch.

### VICTORY_CBV_CARD (new here, on by default)

This one came from reading my own logs after CBV_ROOT. Some of those constants are written by the game's compute shaders, so every frame the CPU sat and waited for the card to finish before it could copy them: about 26 ms in a single wait. Now the card does that copy itself, in the right order (needs `VICTORY_CARD_STEPS=2`, which is the default here).

A/B inside one run, 16 phases of 20 s each:
- waits for the card: 41 → 3 ms a frame
- submitting thread: 114 → 90 ms
- frame: 120 → 99 ms, p90 155 → 108 ms
- no device lost

It only does anything together with CBV_ROOT. `VICTORY_CBV_CARD=0` turns it off.

### VICTORY_THIN_THREADS

Going from 4 to 8 saved me 9.6 ms. 12 was no better than 8. If you have more cores, I'd start at logical threads minus 4 and try ±2. You can compare inside one run: `VICTORY_THIN_THREADS=N`, `VICTORY_THIN_ACTIVE=M` (M smaller), `VICTORY_AB=20,VICTORY_THIN_MORE`.

### VICTORY_PORT_CONSTANTS=1

On my PC it took 12.8 ms off the submitting thread. But PR #2923 says it starves the card over PCIe and should stay off, and the original author saw it get worse on a 12 GB card. So I honestly don't know how it behaves on other machines. Please measure it on yours before keeping it.

### Smaller ones I kept

- `VICTORY_SWEEP_ASIDE=1`: −4 ms
- `VICTORY_LIST_VIEWS_KEEP=1`: −2 ms
- `VICTORY_GUARDS_SHARD` + `VICTORY_SWEEP_ASYNC` from #1925: −2.7 ms together, close to noise
- `VICTORY_SPARE_SCRATCH_MB=512`, `VICTORY_CARD_AWAKE=0`: part of my base set, I didn't measure them separately

My launch switches:

```
--set VICTORY_THIN_THREADS=8 --set VICTORY_PORT_CONSTANTS=1 --set VICTORY_SPARE_SCRATCH_MB=512
--set VICTORY_CARD_AWAKE=0 --set VICTORY_LIST_VIEWS_KEEP=1 --set VICTORY_SWEEP_ASIDE=1
--set VICTORY_CBV_ROOT=1
```

## If your PC is different

- More cores: raise `VICTORY_THIN_THREADS` (see above).
- Older board or slow PCIe: try with `VICTORY_PORT_CONSTANTS` off.
- 16 GB of RAM: lower `VICTORY_SPARE_SCRATCH_MB` to 128–256. It's PC memory kept around for reuse.
- Resizable BAR on: `VICTORY_WC_BAR=runs` was slower for me. I haven't checked `VICTORY_WC_BAR=1`.
- AMD card: I only tested CBV_ROOT and CBV_CARD on NVIDIA. I'd be very curious what happens.

## What didn't help me

- `VICTORY_GUARD_HOT=50` made it 4.6 ms slower.
- `VICTORY_WC_BAR=runs`, `VICTORY_INPLACE=1`, `VICTORY_LIST_VIEWS_TEXTURES=1`: no gain.
- `VICTORY_PAGE_STAMPS=1`, my own `VICTORY_LAZY_READS=1`, `VICTORY_HEAP_ROUND=64`, `GUARD_REST`, `UNDER_WIDE`, `LAND_ECHO`: within noise.
- DLSS Quality instead of Performance: costs card time when the CPU is the limit anyway.
- Extra frame generation on top (MFG Unlocker, Lossless Scaling): at ~10 real fps it looks bad.

## How I measure

The scene keeps changing (5,000 to 11,000 draws a frame), so two separate runs can't really be compared. I compare inside one run:

1. Build with diagnostics: `cargo build --profile diag --features diagnostics -p victory`.
2. Start with `--set VICTORY_AB=20,SWITCH_A,SWITCH_B`. The combination changes every 20 seconds.
3. Stand somewhere busy for 5–8 minutes.
4. Run `python scripts/ab.py <log>`. It brings all phases to the same number of draws and prints one line per combination, with its spread.

If the difference is smaller than the spread, it's noise. I learned that the hard way: a lot of my "wins" disappeared once I started measuring like this.

## Known problems

- CBV_ROOT means a long first start and a shader cache separate from your other builds.
- Once, textures were black for a few seconds at the start of a run, then they loaded. I haven't seen it since.
- Two tests fail here, same as on the base: `ambient::raise_opt_in_chroma_scrub…` (an opt-in feature that's off) and `bury_drops_retired_objects_asynchronously` (flaky under load).
- One PC, one person. That's the main reason I'm posting this.

## If you want to help

I'd be happy to hear from anyone who tries it, good results or bad. Post your CPU and card, `ms/frame` and `that thread worked` before and after, and the `ab.py` output. A bad result is useful too: it shows where a switch should stay off. The submitting thread still takes about 90 of my 99 ms, so that's where I'm looking next. If you have ideas there, I'm all ears.

## Thanks

Most of this branch is other people's work that I merged and measured. Thank you:

- @trustno1-coder, for the project and for keeping it open.
- @101Leafy for #1123, #1713, #1720, #1722, #1728, #1729, #1731, #1735.
- @yeedgrthfgv for #1418 and the sender fixes after it, and @Biskwit for the card_take and off-line card steps commits in it.
- @steven-seagull27 (#1556), @qlfu (#1358), @ballsimulation (#501), @icdmkg2 (#1609), @Rafa7046 (#1662).
- @mikael-jarvinen (#1014), @Amar-D3V (#1571, trees at a distance are back), @paales (#1727, HDR10).
- @wtry-gta (#1925), @vdkipnis (#1927), @imad7x (#1044: my A/B runs grew out of the lab in that PR).
- @FIocker (#2062), @OGShotz (#2116), @birdneststream (#2226), @RB-404 (#2248).
- skornuta, for the memory stack (skornuta/victory-memory-stack 57fb136, GPL-3.0).

I wrote parts of my own code with AI tools (Claude, Codex, Gemini). Every switch here was checked in the game before I kept it.
