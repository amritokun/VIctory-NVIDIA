# Ryzen 9 9900X, RTX 3070 Ti 8 GB, 32 GB DDR5

What was measured on one such PC on 2026-11-28 (Windows 11, the layer started
by VILauncher with `victory run`), the settings it ended with, and what did not
work. Frame rates are the layer's own count; scenes are told apart by their
draws a frame.

## Where it ended

| Scene (draws a frame) | At the start | At the end |
| --- | --- | --- |
| Light cutscenes (1,000-2,000) | 6-14, VRAM past its budget | 30 rendered (the title's own cap), 60 shown |
| Medium cutscenes (2,000-3,500) | 19-25 | 26 rendered, about 52 shown |
| Heavy cutscenes, the boat (3,500-5,000) | about 17 | 24 rendered, about 48 shown |
| The beach (5,000-8,000) | 6-9, textures in patches | 22 rendered, about 43 shown, textures whole |
| Frames over 50 ms, a second | 4-6 | about 3 |
| First cutscene of a session | black for a minute, every session | right from the second session on |

## Settings (VILauncher: Arguments and Switches)

Arguments: `--console series-s`

Switches, on top of VILauncher's `play-foxhound` preset:

```
VICTORY_DLSS=1
VICTORY_DLSS_MODE=performance
VICTORY_STREAMLINE_DIR=C:\NVIDIA\Streamline\bin\x64
VICTORY_FSR_FRAMEGEN=1
VICTORY_FRAMEGEN_X=2
VICTORY_FIDELITYFX_DIR=C:\FSR
VICTORY_TEXTURE_ROOM_PERCENT=90
VICTORY_SHADER_CACHE_DIR=C:\VictoryCache
VICTORY_CARD_AWAKE=0
VICTORY_FAULT_UNLOCKED=1
VICTORY_STORE_BESIDE=1
VICTORY_POOL_CLASSES=1
VICTORY_HELPER_PRIORITY=1
VICTORY_TEXSPK_PASS_MS=8
VICTORY_PASSES_HOT=1
VICTORY_CARD_ROOM_FOR_TARGETS_SETTLE_MS=5000
VICTORY_AMBIENT_REFLECT=1
VICTORY_AMBIENT_REFLECT_IN=CS_TemporalResolve2_Opaque,CS_TemporalResolve1_Alpha
VICTORY_AMBIENT_ALPHA=4
VICTORY_LOG_FILE=C:\Users\<you>\Desktop\victory-log.txt
```

NVIDIA's files: `scripts\get-nvidia-sdks.ps1 -To C:\NVIDIA`; AMD's:
`scripts\get-amd-fsr.ps1 -To C:\FSR`. DLSS Performance (540p inside the
Series S profile's 1080p) is what made room on the card for FSR 3 frame
generation, and it rendered faster in heavy scenes too (24 against 22.6 at
3,500-5,000 draws, 22 against 18.6 at the beach) where Quality's 720p did not
look worth it next to frame generation. Optional:
`VICTORY_WATER_LIGHT=0` takes away the dark blocks in the water behind boats
(the water is then bluer and darker; no frame rate either way).

Not set, on purpose: `VICTORY_OWN_CPUS` (below), `VICTORY_THIN_THREADS`,
`VICTORY_FRAME_INTERVAL_US` (a cap under the title's rate made cutscenes
stutter and cut their sound).

## Precaching

`PRECACHE.cmd` (in the repository's folder, with the game closed) translates
every shader of the title and builds the pipelines earlier runs wrote down,
into `C:\VictoryCache` (the `VICTORY_SHADER_CACHE_DIR` the runs read), with the
`victory.exe` VILauncher built: the NVIDIA driver keeps pipelines by program
path, so another copy's are built again. It asks once for the game folder
(kept in `game_dir.txt`). It takes a while the first time; stopped, the next
run goes on from there. Worth running after a new build, a new NVIDIA driver,
and before areas not played yet. (XSEmu Launcher offers pre-caching only for
the runners it ships; a repository added as a custom runner gets none.)

## The PC itself

- **The graphics card in PCIe x16.** It ran at 4.0 x8: on the Gigabyte X870E
  AORUS PRO an M.2 drive in `M2B_CPU` or `M2C_CPU` halves the graphics slot.
  The drive moved to another slot: x16, 25 to 28 frames a second where the
  card waited for memory read over the bus. Check with
  `nvidia-smi --query-gpu=pcie.link.width.current --format=csv`.
- **A page file of 16 to 32 GB.** With 32 GB of RAM the system's commit
  limit, not the RAM, ran out (3.8 GB left with 7.1 GB of RAM free), and the
  layer held back texture prefetch for the whole session.
- **Other programs closed.** With a browser and the rest open, 3 GB of RAM
  was left and the same holding back came on.
- The NVIDIA driver's shader cache at its largest.

## What the code does for it

- A render target reserve sized to an 8 GB card, given up once the targets
  hold 1 GiB (the Series S profile's never reached half of the flat 3,072 MB,
  which stayed kept for whole runs while textures waited).
- `VICTORY_SHADER_CACHE_DIR`: VILauncher emptied its cache folder after a
  change of its options or an update (7 of 11 sessions began with no
  translation and no pipeline library).
- `VICTORY_POOL_CLASSES`: small and large textures in blocks of their own.
- VIctory-Neo's merge (KyleS98): no keep-awake loop on the card, write faults
  without the write watch's lock, the reflections' hold indoors.
- `VICTORY_OWN_CPUS=auto` does nothing on a die of twelve: the title's sixteen
  processors spill onto the other die, and the layer's threads crowded there
  beside them (heavy scenes 16.5 frames a second with it, 22.6 without).
- VIctory-Neo's proof of waterfalls by their shape is off
  (`VICTORY_WATERFALL_SHAPE=1` turns it on): it drew a face's skin as coloured
  stripes. It was worth 3 to 5 frames a second on the boat. In compute
  programs alone (`VICTORY_WATERFALL_SHAPE=compute`) it broke another face
  and gained only in scenes of 2,000 to 3,500 draws.
- Upstream's #938 (shared memory past the header's size for 25 face programs)
  is off by default here (`VICTORY_LDS_BOUNDS_EXEMPT=faces` turns it on): on
  this card it drew a policewoman's skin as coloured noise, and with the
  bounds kept every face was right. Upstream's #81 (no pipeline library saved
  mid-burst), #1179 (texture slots given back by the texture queue's line,
  neutral stand-ins) and #949 (the water portal program on 32-lane waves) are
  in.

## What did not work

| Tried | What came of it |
| --- | --- |
| `VICTORY_VRAM_BUDGET_MB=5000` | 3 fps: what left the card went to the PC's memory, read over the bus |
| `VICTORY_SELECTIVE_BARRIERS` (no wait for barrier groups that order no write) | 4 % of the groups qualified, and the title stopped submitting: 3.5 fps |
| `VICTORY_INDIRECT_ONE_WAIT` | No indirect command is clamped one at a time in this build |
| Leaving out the title's heaviest passes | Nothing measured (0.3-1 ms each) for what they may draw |
| `VICTORY_WATER_LIGHT=0` for speed | The same frame rate |
| `VICTORY_THIN_THREADS=12` with more pool threads | Textures and light came later |
| `VICTORY_THIN_THREADS=6` with `VICTORY_OWN_CPUS=auto` | Slower everywhere: more threads on the same twelve processors |
| FSR 3 frame generation 2x with DLSS Quality | 40-59 shown, but on 8 GB the textures waited and cutscenes went black while pipelines were made (with DLSS Performance, the shader cache and the texture block classes it fits: above) |

## What the frame waits for now

The card at 70-93 % busy in light scenes; in heavy ones the title's own
threads and the layer's thread that prepares submissions (35-45 ms a frame
at 4,000 draws and more). Thousands of small commands, each between waits the
title asks for, keep the card at about half its power.
