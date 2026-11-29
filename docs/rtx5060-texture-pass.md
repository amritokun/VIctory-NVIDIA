# Skip texture queue ordering after the frame budget runs out

In [run H](test-results-2026-11-29.md), an RTX 5060 8 GB, Ryzen 5 9600X and 16 GB of RAM ran the Series S profile with DLSS Quality and 2× frame generation. The [texture analysis](textures-h-cause.md) recorded more than 12,000 due slots, frequent budget exhaustion at 8 ms and about 600 ms per five seconds spent before the texture loop preparing due slots. That preparation time covers all passes. The portion that can be saved remains to be measured in game.

When the frame has already spent its full texture-pass budget, the flat queue still processes remaps and publishes completed uploads. The pass then returns before collecting and ordering the due slots. The decision uses the largest budget the next pass could receive, including catch-up when VRAM and RAM allow it. A pass for a synchronous bake keeps its separate budget. The existing fast path for the indexed queue is preserved.

## Hardware validation

Compare this change with `faa1d7cf` using the same save, route and Series S, DLSS Quality and 2× frame generation settings. Use `VICTORY_TEXSPK_PASS_MS=8` for both runs and retain the 1 MiB copy windows from run H. Compare the time spent preparing the texture queue over the same stretch, the pending texture count, FPS p10 and any visible texture delays. A useful run should also record VRAM warnings and stale copies with `VICTORY_REFRESH_CHECK=1`. Run J recorded twelve stale-copy warnings with 4 MiB copy windows, so that setting would make this comparison harder to interpret.

## RTX 5060 startup test on `0ec72538`

The player reported several freezes at startup and a missing reflection in eyeglasses. The process closed through its window after about 4 min 22 s. Windows had 4,585 MiB of available physical memory before launch. At frame six, VIctory reported 934 MiB free and about 38 GiB of commit headroom, with 10 MiB of texture staging. The external sampler later recorded 22 MiB free and a peak of 20,609 MiB of private memory. These figures point to severe physical memory pressure early in the run. The low staging use at frame six gives little reason to lower the texture upload budget to address that startup spike.

The log contained 77 Streamline warnings about a frame interval over 100 ms, 142 notices about textures uploaded again after changing, and a final summary with zero failed host pipelines and zero untranslated shaders. These events do not identify the pass that draws the eyeglass reflection. This run used the default Series S path with the ray-tracing builder off. Compare the same camera and lighting before changing the renderer, and check whether the lens surface is present and only the reflected image is missing. The default reflection estimate is off because earlier play tests showed colour artifacts.

The launcher inherited `RUST_LOG=warn`, so the run has no FPS, texture queue timing or page-fault counters suitable for comparison. Use `--set VICTORY_LOG=info` for the next measured run and confirm an INFO row is present before starting the route. Record free physical memory before launch, startup time to the same scene, page faults per second, and the `ms taking the slots due` field once gameplay begins. A fresh game uses a different starting scene from run H and needs its own baseline.

## RTX 5070 community report

On an RTX 5070 12 GB with 32 GB of RAM, the [community test](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/2334#issuecomment-7256031163) reported one compute `0x8007000e` in the cumulative pipeline summary, zero untranslated shaders, and no stale-copy or out-of-VRAM messages. The excerpt includes about 1,750 MiB of free physical RAM, more than 20 GiB of system commit headroom, and substantial texture queue lock waits and paging activity. The summary alone cannot tell whether Direct3D refused the pipeline or the compile guard deferred it before the driver ran. The two previously used the same HRESULT inside the pipeline builder.

The builder now distinguishes a deferred compile from a driver error. The normal pending queue already retries deferred compiles. Optional diagnostic retries also go through the compile guard. A real driver allocation error retains its HRESULT and now logs available physical memory and commit when Windows can provide them. To identify a repeat, capture the first `host pipeline failed (logged once per key)` line with its shader key and the surrounding `memory guard` and `process memory` records. Keep raw captures outside the repository.
