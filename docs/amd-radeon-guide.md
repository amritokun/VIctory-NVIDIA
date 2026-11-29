# Running VIctory-NVIDIA on AMD Radeon GPUs

This guide covers running VIctory-NVIDIA on AMD Radeon GPUs (RDNA 2, RDNA 3,
RDNA 4) where DLSS is not available but FSR 3 frame generation works.

## Quick start

```
victory.exe play game_scarlett_master.exe --console series-s --execute
```

Or use `Play-MyRig.cmd`, which detects your GPU and picks settings automatically.

## What works on AMD

| Feature | AMD status | Notes |
|---------|-----------|-------|
| FSR 3 frame generation | ✅ 2x | Needs `amd_fidelityfx_*.dll` |
| FSR upscaling | ✅ | The game's own upscaler (Series S profile) |
| FidelityFX upscaler (PC) | ✅ | `VICTORY_PC_FSR=1`, the SDK's PC version |
| Shader translation | ✅ | wave64 native on RDNA |
| Ray tracing | ⚠️ Experimental | Very slow (~3 fps), broken picture |
| DLSS upscaling | ❌ | NVIDIA only |
| DLSS frame generation | ❌ | NVIDIA only |
| MFG Unlocker | ❌ | NVIDIA only |

## Recommended settings for 8 GB VRAM / 32 GB RAM

The launcher's `play-rig.ps1` picks these automatically, but for manual use:

```bat
set VICTORY_OUTPUT=1920x1080
set VICTORY_FULLSCREEN=1
set VICTORY_KBM_GTA=1
set VICTORY_FIDELITYFX_DIR=path\to\FidelityFX\signedbin
set VICTORY_FSR_FRAMEGEN=1
set VICTORY_FRAMEGEN=1
set VICTORY_TEXTURE_NO_WAIT=1
set VICTORY_THIN=1
set VICTORY_LEVELS_ON_DEMAND=1
set VICTORY_LOG=warn

victory.exe play game_scarlett_master.exe --console series-s --execute
```

### Why `--console series-s`?

Without DLSS, the game's own upscaler only takes Series S input sizes. The
Series S profile renders at a lower internal resolution, which the upscaler
then scales up. This is the only way FSR 3 frame generation works on non-DLSS
cards.

## Getting FSR 3 files

```
victory.exe get-fsr
```

Or manually place these AMD DLLs (from the FidelityFX SDK) where `victory.exe`
can find them:

- `amd_fidelityfx_loader_dx12.dll`
- `amd_fidelityfx_framegeneration_dx12.dll`

The first start of `victory.exe` asks whether to download them from AMD's
GitHub. Set `VICTORY_FIDELITYFX_DIR` to point to a folder containing them.

## Wave width

AMD RDNA GPUs run 64-wide waves (wave64) natively. Do **not** set
`VICTORY_HOST_WAVE=32` (that is for NVIDIA's 32-lane warps). The layer detects
the GPU's native wave width automatically.

## Shader preloading

The first start compiles every shader (~10-20 minutes on a mid-range CPU).
Subsequent starts load from cache and are much faster (~1-2 minutes).

To preload all shaders before the first play:

```
victory.exe preload path\to\game_folder
```

## Known issues on AMD

1. **No ray tracing by default** — switching it on gives about 3 fps and
   broken shadows. Leave it off.
2. **First run stutters** — shader compilation causes frame drops. Run
   `preload` first, or accept the stutters on the first run only.
3. **8 GB VRAM is tight** — the game can use over 6 GB. Close other GPU-heavy
   applications before starting.

## Tested hardware

| GPU | VRAM | RAM | FPS (no frame gen) | FPS (FSR 3 2x) |
|-----|------|-----|-------------------|-----------------|
| AMD Radeon (RDNA) | 8 GB | 32 GB | ~15-20 | ~30-40 (est.) |

Contributions of AMD benchmark data are welcome. Open a PR or issue with your
GPU model, driver version, and FPS measurements.
