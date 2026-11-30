# Texture work under VRAM pressure

In a local RTX 5060 8 GB session at `4c20058c`, the log reported 40 queue samples where new textures waited for room, 30 texture changes discovered after the first upload, and six prelude uploads left out after the host wrote the texture. The test reached gameplay and closed normally. The shader copy checker reported zero stale buffer copies. These counts identify several paths to investigate and do not map each visual defect to a log line.

The supplied GDKX reference for Xbox sampler feedback describes hardware support for feedback about what the GPU samples. VIctory already records recently sampled indexed slots. During a regular texture pass with no VRAM room, use those marks to put recently sampled due slots first, including rechecks of textures already on the card. Keep the recheck metadata paired with each slot. Existing room, commit, and per-pass limits still govern admissions and work. The background order applies after the sampled slots.

`VICTORY_DUE_HOT_FIRST=0` restores the former queue order. `VICTORY_DUE_HOT_FIRST=1` asks for the new order even when room is available. Without a readable feedback mark, the slot follows the normal order. This change does not merge PC RAM and VRAM or change the contents, layout, or mapping of any texture. The remaining alias invalidation and prelude warnings need separate evidence before changing those paths.

## Local verification

The Windows release built, 73 descriptor tests passed, and the staged asset check passed. A regression test checks that a sampled recheck keeps its fingerprint when it moves ahead of background slots.

One run per revision used Series S, 1440p, DLSS Quality, 2x Frame Generation, XMem diagnostics, and copies of the same shader cache and save state. The table covers the first 45 seconds after the first log sample with at least 2,000 draws per frame.

| Measurement | Parent | Patched |
| --- | ---: | ---: |
| Rendered FPS, median | 5.6 (7 samples) | 8.1 (8 samples) |
| Buffer copy time, median | 80.4 ms/frame | 60.8 ms/frame |
| Queue samples blocked by VRAM budget | 8 | 8 |
| Texture changes discovered after upload | 4 | 0 |
| Skipped prelude uploads | 1 | 0 |
| Peak due slots | 29,016 | 33,035 |

The patched run reached gameplay and closed normally. The logs show different scene timing and workload. The higher peak backlog and recurring budget pressure remain. These runs do not establish a causal frame-rate gain or confirm a visual fix for all textures.
