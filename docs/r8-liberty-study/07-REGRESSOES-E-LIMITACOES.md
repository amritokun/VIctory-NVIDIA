# Failed experiments, regressions and limits

| External observation at the pinned revisions | VIctory consequence |
| --- | --- |
| Android direct calls: no measurable benefit, larger APK (PORTING §1) | Do not spend effort bypassing dispatch before attribution. Compare against R0 feed timing and control binary size. |
| Faster renderer or pinning can expose a freed-object race. PORTING §5 and H/android/android_stale_object_guard.cpp | Treat latency/overlap changes as concurrency changes. A mapping-access epoch only proves mapping access, not object identity or semantic lifetime. Preserve title-visible fence effects and validate teardown/reset/resource reuse. |
| Never-signalled fences and unhandled faults caused stalls. Bounded waits and proper fault chaining are separate mitigations (PORTING §§2–3) | Compare to RTX 4070's unsent-fence plus locked-submit deadlock. Timeout is a diagnosis/failure contract. Retirement still needs completion. Never wait under a producer lock. |
| Turnip null-fragment pipelines corrupted attachments, and one light shader was skipped to avoid hangs (PORTING §3) | Backend-specific workarounds need output validation and explicit failure attribution. Skipping GPU work cannot count toward equivalent throughput. Compare to unresolved translated shader refusals in R5. |
| Shadow range reduction collapsed shadows, missed by nighttime benchmarking. An earlier FPS guard could get stuck. Reflection rate and distance controls change effects (PORTING §§4–5) | Use independent day/night, motion and views when an equivalence claim depends on visible state. Require pixel and byte oracles beyond one performance scene. |
| The Android descriptor-set limit drove UBO layout changes. Driver and mobile measurements have limited coverage (PORTING §§3,7) | Root/heap compatibility and RTX 4070 bus costs require a separate study. Stay conservative on D3D12.X sparse visibility and unknown dynamic indices. |
| Desktop had a distinct cached replay route and Mac opted into native SSE arithmetic. Neither pinned tree establishes an isolated RTX 4070 result | Preserve correctness fallbacks. The prior copy-queue slowdown, universal zero-copy tradeoff and double reconciliation remain locally stronger negative evidence. |

This was a static examination of pinned revisions and documented experiments. It does not establish an exhaustive regression history for Mac, Lifter or Desktop. Report-level bundled results, abandoned alternatives and code present at HEAD are different evidence classes.

[Android port notes](https://github.com/niezov/LibertyRecompAndroid/blob/bc5e88607636a96f7c4ab6244b6f96e215fc384d/docs/android/PORTING.md) · [Historical negative results](../findings-rtx4070.md)
