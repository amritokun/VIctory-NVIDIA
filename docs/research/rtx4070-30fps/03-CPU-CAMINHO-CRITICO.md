# CPU critical path

The historical 45–56 ms is plausible as a category, but unresolved at HEAD. queue.rs:786 enters the ordered path. host.rs:8649 combines collection, refresh and pending-writer dependencies with publication. Measure CPU service separately from entering-to-return wall time and time waiting for the GPU. An async worker can shorten the caller's wall time while leaving the production rate unchanged.

| Candidate | Static evidence | Elimination mechanism and boundary |
| --- | --- | --- |
| Clean refreshes | shadow.rs:6186 and :4619 have update and stale-page logic. host.rs:12778 sifts requests. | Validate a range once for a stable submission epoch, with fallback for untracked/aliased writes. Coalesce equivalent requests before locking. Never move a request across an intervening title copy or GPU write. |
| Write-watch work | watch.rs:565,1095 collects kernel evidence; :3220 and :3301 add notifications. | Use notifications to avoid asking about covered ranges only. Native CPU stores and unknown alias/kernel writers still need conservative observation. Measure query time plus protection and fault costs. |
| Pending writers | host/card_steps.rs:341,496 and host.rs:7832 can forward or merge. | Index writer spans once per ordered submission, reuse candidate lists, preserve producer order. Out-of-range negative results need remap invalidation. |
| Locks and allocations | shadow.rs:7522,7587 global resource index; watch.rs:397 lock instrumentation; host/send.rs:215 pools by fit. | Collect lock hold/wait percentiles and allocations by stage. Reuse lists and scratch per worker only for measured churn. Sort/coalesce once where result has multiple consumers. |
| Descriptor walks | host/aside.rs:1–12 already moves heap work; descriptor/slots.rs:86,143 uses bitmap allocation and batch release. | Reuse a heap-range summary if heap generation, view/resource identity and binding range match. Invalidate on descriptor overwrite/copy, remap, resource death and slot reuse. Measure walks and written slots independently. |
| Serial publication | queue/behind.rs:1–24 and host.rs:11877 already support async dispatch and multicore refresh. | Separate immutable planning from commit. Capture list/dependency metadata off-thread. Keep fresh bytes, state transitions and queue/fence publication at their observable order. Parallel independent spans only. |

The code supports workloads proportional to requested coverage, descriptors or live carded copies depending on path. It does not establish that each normal frame scans every buffer. Measure candidate/unique ratios, per-submit batch distributions and landed dirty bytes before deleting any checks. E1 reports preparation versus publication, P95 lock stalls and CPU consumption across worker threads.
