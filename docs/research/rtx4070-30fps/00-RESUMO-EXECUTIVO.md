# RTX 4070 architecture audit and 30 FPS roadmap

Scope: static audit of branch docs/rtx4070-findings, HEAD 6ce37af5d22b090f006e9b1a52ed343b9c6a5365, initially clean. The locally recorded origin/main was 829188e9. The report and this study are in English. No build, test, title run or configuration change was performed.

1. **Still applicable.** Discrete-GPU shadows, submission-time validation, GPU helper work, readback and bus traffic remain architectural costs. Their historical magnitudes require a new capture.
2. **Already addressed in code.** Submission-owned send data, multicore refresh preparation, deferred descriptor walks, dirty-run packing, selective BAR-backed allocations and an opt-in ordered submission worker exist. Their RTX 4070 effectiveness is unverified.
3. **Still open.** The cost of proving clean ranges, conservative readbacks, residency pressure, translation refusals on this workload, and the cause of slow mode. The reference's specific deadlock and shader failures cannot be identified from its aggregate description.
4. **Avoid repeating.** Universal zero-copy, page-by-page fallback, blanket title barrier removal, generic copy-queue migration, earlier clamps without producer proof, and a CPU-only plan.
5. **Top five.** Establish a synchronized baseline, eliminate repeated clean-range checks, remove redundant upload bytes and choose staging placement by measured access, isolate GPU idle from actual execution and optimize the dominant helper or shader, and skip unnecessary readback through proven interval ownership.
6. **Largest architectural exposure.** Native title stores and GPU writes share console addresses, but host resources require ordered reconciliation. The current largest measured bottleneck is unknown. Historically CPU and GPU were close, with slow mode adding the largest transient cost.
7. **30 FPS.** A path is technically plausible only if the workload can retire at least about 15 ms less GPU time on the historical normal path and CPU feed keeps up. The evidence does not establish that this is achievable. Historical title-attributed work alone was about 41 ms, with unresolved attribution to waits.
8. **Missing evidence.** Stable hardware, matched current normal/slow captures, queue-ready versus executing time, alias/I/O coverage, requested versus transferred bytes, GPU budget/migration telemetry and shader failure identities.
9. **First intervention.** R0, the paired baseline and correctness oracle. R1 is the first candidate for a production change if counters show repeated clean-range work.

[Architecture](01-ARQUITETURA-ATUAL.md) · [Report crosswalk](02-CRUZAMENTO-COM-RELATORIO.md) · [Performance budget](09-ORCAMENTO-30FPS.md) · [Roadmap](10-ROADMAP-IMPLEMENTACAO.md) · [Validation](11-EXPERIMENTOS-VALIDACAO.md)
