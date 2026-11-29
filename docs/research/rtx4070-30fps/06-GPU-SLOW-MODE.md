# Slow mode hypothesis order

Order reflects historical evidence and the host topology, with room to reorder after the current baseline. Fixed clocks/temperature and increased power narrow some explanations but do not identify the resource bottleneck. Equal draw count does not fix shader input, dispatch work, residency or GPU scheduling.

| Priority | Hypothesis and anchors | Discriminator |
| --- | --- | --- |
| 1 | Bridge transfer/queue contention or excessive handoffs. Dedicated COPY caused a similar historical effect. host/upq.rs:109 and host.rs:7485 and :7547 expose distinct upload and relay paths. | Capture active engines, fences, concurrent traffic and queue-ready durations through onset/recovery. A/B one queue feature at a time with the same bytes. Slow mode with all relevant queues idle weakens contention. |
| 2 | Local budget pressure, migration or heavy access to nonlocal allocations. host.rs:15445 and shadow.rs:750,4899 report/limit pressure. | Correlate WDDM migration and process budgets with per-resource use and link traffic. Vary headroom while holding scene/clock/profile fixed. Aggregate nonlocal allocation without access or migration evidence is weak. |
| 3 | DIRECT dependencies or CPU delivery gaps inflate attributed pass time. host.rs:8649 and list.rs:3622. | Distinguish CPU ready, GPU pending and GPU executing. If actual instructions/cycles are stable but ready time grows, test the preceding dependency instead of shader code. |
| 4 | Driving changes workload per command or streaming contention. memory.rs:29–55 and dstorage.rs:1954,2442. | Match PSO groups, geometry/dispatch counts and active warps, I/O, decode and queue progress. Replay controllable inputs and retain transition windows. |
| 5 | Concurrent title compute on a separate host queue or external scheduling/driver effect. host/two_queues.rs:1–19 weakens the title-queue explanation at HEAD. | Use actual queue identities and engine contexts, including non-VIctory work. A logical compute queue or board power is insufficient to establish concurrency. |

E6 uses continuous low-overhead telemetry and manual trigger windows so warm-up and transition are visible. Keep PCIE speed as a covariate. Distinguish read traffic on PCIe from data moved due to VRAM eviction, and both from contention on the card's memory fabric.

[Microsoft DXGI video memory budgets](https://learn.microsoft.com/en-us/windows/win32/api/dxgi1_4/nf-dxgi1_4-idxgiadapter3-queryvideomemoryinfo)
