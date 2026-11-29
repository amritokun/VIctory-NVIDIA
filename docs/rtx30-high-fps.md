# RTX 30: 60+ fps shown, and ray tracing that runs

Measured on one PC: an RTX 3090 24 GB (driver 621.40), a Core i9-9900K, 48 GB RAM and Windows 11. The build was
v2026.11.29.02 from source with #2993. Each run was about 10 minutes, unattended, walking through the world. Background and logs: #2973.

## Results (Series S, DLSS Quality)

| Setup | Rendered fps (avg / median) | Shown |
|---|---|---|
| FSR 3 frame generation x2 | 13.6 / 13.8 | about 27 |
| DLSS frame generation through MFG Unlocker, x3 | 16.6 / 17.1 | **60-73** |
| The same with ray tracing on | 6.5 / 6.4 | **about 41**, but one run ended with the device removed after about 4 minutes |

The rendered frame rate is held by `victory-submit`, at about 64 ms of work a frame; the card idles behind it. Frame generation turns those frames into a smooth picture. With a base this low it adds some input lag, and fast motion can smear.

## 1. The page file (do this first)

The title reserves about 33 GB of memory ("commit"). With Windows' automatic page file, often 4-8 GB, and other programs open, the commit limit (RAM plus page file) ran out on this PC:

| Page file | Commit left | Effect |
|---|---|---|
| automatic, 6.6 GB | 0.3 GB | the driver refused pipelines (`E_OUTOFMEMORY`, F3's "DRAWS SKIPPED"), 100+ memory-guard refusals, 3.5 fps |
| fixed 64 GB | about 60 GB | 0 refusals, 18-20 fps rendered standing (v2026.11.29.01) |

In an **administrator** PowerShell, from the repository folder, then restart the PC:

```powershell
powershell -ExecutionPolicy Bypass -File scripts\set-pagefile.ps1
```

To go back to Windows' automatic page file (then restart):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\set-pagefile.ps1 -Default
```

`-Show` prints what is set now and changes nothing. The script checks first that the drive has the room (the size plus 8 GB free).

## 2. DLSS multi frame generation on an RTX 20 or 30 (x3)

In F1: **FRAME GEN TYPE** DLSS, **MFG UNLOCKER** ON, **FRAME GENERATION** x3, then restart. In `victory-settings.txt` that is:

```
VICTORY_MENU_FG_TYPE=dlss
VICTORY_MENU_FRAMEGEN=3
VICTORY_FRAMEGEN=1
VICTORY_FRAMEGEN_X=3
VICTORY_MFG_UNLOCKER=1
```

MFG Unlocker keeps its own multiplier in `RTXMFG-UI.ini` beside `victory.exe`. It started at `Multiplier=2` here, and only `Multiplier=3` gave x3. It is someone else's mod (README, "MFG Unlocker"), not NVIDIA's and not this fork's. With `Multiplier=2` it showed fewer frames than FSR 3's x2 on this PC (about 23 shown against 27), because DLSS frame generation also costs rendering time.

Playing on a keyboard? For keyboard keys in the prompts in place of Xbox buttons, set F1 **CONTROLS** to KEYBOARD (`VICTORY_CONTROLS=keyboard`). That option is already in main (since v2026.11.29.02); the runs here used it.

## 3. Ray tracing without the startup freeze

With `VICTORY_BVH_BUILDER=1`, ray tracing froze at frame 2 in 3 runs of 3 on this PC. Each time, the process could not be ended and Windows could not restart without a power-off. The cause was the early low-memory reservation the builder turns on (`upload.rs` `reserve_early`, 3,200 MB). Without it, 0 freezes in 3 runs:

```
VICTORY_LOW_EARLY_MB=0
```

Ray tracing then costs most of the card (about 7 fps rendered, the card 99 % busy in the structure builder, #1370). After `victory warm`, the first run's pipelines are made ahead; on a cold cache that run is under 1 fps.

## What this asks of main

- **#2993**: `CS_TraceShadowRays_FullAdaptive`, the last untranslated program of `shaders.rpf`, translates. This is a retry only, so every other program is byte-identical.
- **The early reservation**: off by default, or made only when `no room left below 2^37` was seen. A 24 GB card did not need it and froze with it.
- **A warning at start** when the commit left is low, naming `scripts\set-pagefile.ps1`.
