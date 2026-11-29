# Opportunities beyond the report

| Opportunity | Existing anchor | Candidate and stop condition |
| --- | --- | --- |
| One index of ordered spans per submission | host/card_steps.rs:341,496, host.rs:12778 | Share immutable range classifications across refresh, copies and pending-writer planning. Preserve sequence barriers. Stop if bytes visited or locking do not fall. |
| Descriptor preparation snapshots | host/aside.rs:27,55, descriptor/slots.rs:86,143 | Incremental dirty-slot runs and cache validated descriptor range metadata across lists. Stop on unstable contents or lack of critical-path savings. |
| Buffer lifetime and residency by reuse | shadow.rs:514,750,4899, residency.rs:251,298 | Record use class and migration cost. Keep GPU-hot resources local and prioritize retirement of cold duplicates. Reject if it adds budget oscillation or refetch stalls. |
| Move visibility demand instead of copying everything | land/reads.rs:1–22, host.rs:7832 | First identify CPU consumers and guest writes by class. Optimize GPU-only or fully overwritten ranges before considering demand faults. |
| Keep streaming away from the render critical path | dstorage.rs:1954,2167,2442 | Attribute worker saturation and decode scratch. Bound admission and pool buffers only if E7 shows contention or churn. Preserve completion order. |
| Separate compile hitches from steady state | pipeline.rs:254,1270, pipeline/library.rs | Measure translation/PSO cache misses and joins. A warmed benchmark bounds their impact. Optimize request deduplication only if misses or duplicate work are critical. |

The local [unified-memory audit](../../unified-memory-audit.md) records distinct upstream experiments on other rigs, including delayed copy-back at 1.7–2.0× eager cost and discrete in-place memory losing to a VRAM copy in a synthetic workload. These are secondary evidence for this study. D3D12's explicit memory management offers the transferable principle of suballocating lifetime-bounded storage and publishing fences before reuse. VIctory must additionally reconcile native CPU aliases and uninstrumented writes. A portable UMA assumption or an address-import solution from a different system cannot be transferred without that coverage.

[Microsoft D3D12 memory management](https://learn.microsoft.com/en-us/windows/win32/direct3d12/memory-management)
