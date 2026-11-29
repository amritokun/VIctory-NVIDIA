# Adaptive texture wait on the first scene

Run with `--set VICTORY_STARTUP_TEXTURE_WAIT=1` and frame generation off. The first busy 3D frame starts the loading screen if more than 128 indexed texture slots are due. The title keeps presenting behind the screen so it can discover resources and submit uploads. Video presents bypass the screen.

The screen releases when the latest texture pass reports at most 128 due slots, when no upload or queue progress is observed for three seconds, or after a ten-second safety limit. The queue includes descriptor slots that may share a texture. Its count does not prove residency of the textures visible in the first shot. The title and its audio can advance while the screen is shown.

## November 29 local trial

The trial used a local release based on `v2026.11.29.02` (`1082df39`), an RTX 5060 with 8 GB VRAM, 16 GB system RAM, Series S, 1440p, DLSS Quality, and frame generation off. The screen began with 881 due slots. Uploads continued while new slots arrived. The safety limit released the screen after 10.024 seconds with 14,774 still due. The session later stopped on `0x8007000E` while closing a D3D12 command list. This run exercised the loading screen and its fallback. Whether it improves the opening frames remains unverified.

The log messages beginning with `startup textures:` record the initial queue size, the wait and its release reason. Compare the first visible frame and its texture issues on a matched route before changing the defaults.
