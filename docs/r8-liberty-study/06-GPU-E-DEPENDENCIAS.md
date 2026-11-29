# GPU work and dependencies

| External technique | Equivalence and Windows transfer |
| --- | --- |
| Android's cheaper Xenos multiply sequence, PORTING §4 | Bit-exact rewrites are transferable as a method. Plain IEEE arithmetic is equivalent only for inputs where Xenos/host behavior agrees. RDNA2 semantics differ. R5 must prove its own identities including zero, NaN, denormal, signed zero and precision modifiers. |
| Early tests, G/graphics_system.cpp InspectEarlyFragmentTests and variant selection | Conditional. Check depth and stencil observability, discard, UAV effects, sample coverage and queries. VIctory list.rs:3306,3622 and the pixel lowering govern state/equivalence. No blanket force-early flag. |
| Reuse an open lighting pass and avoid intermediate resolves, Android RecordResolve and PORTING §4 | Potentially equivalent if attachment contents and layouts, subresources, read-after-write ordering, sampling, and render target compatibility are provable. Compare with VIctory host/card_steps.rs and list.rs resource states. Focus on bridge-introduced intermediates. |
| Pipeline prewarming and binding reuse, TryPrewarmDrawPipeline/GetOrCreateDrawPipeline | Cold-path reduction, already analogous to pipeline.rs and pipeline/library.rs. Measure misses, stalls and shared cache contention separately from warmed GPU work. |
| Draw merging / fixed draw cost | Snapdragon per-draw timings are platform-specific. Start with shared preparation and leave draw semantics intact. The RTX 4070 ExecuteIndirect microbenchmark argues against treating the API call itself as the dominant cost. |
| Turnip sysmem mode | Historical Android driver/tiler result. Transfer the measurement of pass splits and resolves. The driver flag and measured effect have no Windows analogue established here. |
| Output cap, FSR1, population, draw distance, reflection range/rate, skipped light-volume draws and loop watchdog | Workload/quality or correctness tradeoffs. Excluded from equivalent optimizations. Conditional reflection suppression needs proof that every downstream use and later frame sees identical state. Mac RT, temporal and denoising options similarly need separate equivalence assessment. |

Use a dependency DAG and compare the submitted and executed timelines. Identify GPU-ready gaps, busy execution, queue transfer contention and critical dependency waits separately. Same draw counts do not prove identical work. Acceptance requires equivalent outputs and fewer exclusive critical-path milliseconds. A lost effect cannot count toward the 33.33 ms budget.

[Android port notes](https://github.com/niezov/LibertyRecompAndroid/blob/bc5e88607636a96f7c4ab6244b6f96e215fc384d/docs/android/PORTING.md) · [Prior GPU audit](../research/rtx4070-30fps/05-GPU-SHADERS-E-BARREIRAS.md)
