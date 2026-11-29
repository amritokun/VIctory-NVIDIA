# Skip texture queue ordering after the frame budget runs out

In [run H](test-results-2026-11-29.md), an RTX 5060 8 GB, Ryzen 5 9600X and 16 GB of RAM ran the Series S profile with DLSS Quality and 2× frame generation. The [texture analysis](textures-h-cause.md) recorded more than 12,000 due slots, frequent budget exhaustion at 8 ms and about 600 ms per five seconds spent before the texture loop preparing due slots. That preparation time covers all passes. The portion that can be saved remains to be measured in game.

When the frame has already spent its full texture-pass budget, the flat queue still processes remaps and publishes completed uploads. The pass then returns before collecting and ordering the due slots. The decision uses the largest budget the next pass could receive, including catch-up when VRAM and RAM allow it. A pass for a synchronous bake keeps its separate budget. The existing fast path for the indexed queue is preserved.

## Hardware validation

Compare this change with `faa1d7cf` using the same save, route and Series S, DLSS Quality and 2× frame generation settings. Use `VICTORY_TEXSPK_PASS_MS=8` for both runs and retain the 1 MiB copy windows from run H. Compare the time spent preparing the texture queue over the same stretch, the pending texture count, FPS p10 and any visible texture delays. A useful run should also record VRAM warnings and stale copies with `VICTORY_REFRESH_CHECK=1`. Run J recorded twelve stale-copy warnings with 4 MiB copy windows, so that setting would make this comparison harder to interpret.
