# PCIe, residency and BAR-backed uploads

host.rs:15619,15642 detects and creates mapped GPU upload memory. host/send.rs:197,215 already chooses it conditionally and falls back to system upload. shadow.rs:803 and :3877 cover distinct mapped shadow classes. host/send.rs:331,485 packs selected ranges and word scatter, so a universal 64 KiB send quantum is unsupported at HEAD. Allocation/reservation granularity, write detection and actual bytes copied are separate. The historical 26–28 MB and 4.8–5.5 ms are controls for E4.

| Access class | Candidate | Preserve |
| --- | --- | --- |
| CPU write once, GPU read once | Sequential writes into existing pooled GPU_UPLOAD versus ordinary upload. Avoid CPU reads or read-modify-write through WC mapping. | Fence-bound reuse, CPU memory ordering and local budget headroom. |
| CPU-written, heavily GPU-read | Selective mapped VRAM or DEFAULT shadow with packed dirty sends. | Resource state, reference stability and CPU/consumer latency. |
| GPU-updated and frequently read on-card | DEFAULT residency with explicit CPU updates and controlled relay. | GPU-produced bytes and deferred visibility. |
| CPU-visible readback | Dedicated READBACK and proven range skips. | Current fence, full visibility and CPU last-writer priority. |
| Low GPU reuse, true UMA or constrained VRAM | Controlled in-place A/B by access frequency. | Avoid repeated discrete PCIe reads and alias/remap invalidations. |

For safe volume reduction, start with known dirty data disjoint from pending writer bytes and pack contiguous intervals. Write-watch can prove pages touched, but cannot say which untouched bytes inside a touched page may be GPU-newer. Use correct snapshots or explicit range masks for mixed ownership. Measure payload versus padding and bus bytes, at least P50/P95 submit and GPU copy cost, and pressure/evictions. The historical effective bandwidth at 27 MB / 5 ms is about 5.4 GB/s, with overhead bundled in. Under an ideal same-cost-per-byte model, 27→8 MB saves ~3.5 ms on that copy stage. Fixed overhead, split-copy cost and overlap can reduce the critical-path gain to zero. X8→x16 is a hardware experiment, not a software gain.

[Microsoft heap types](https://learn.microsoft.com/en-us/windows/win32/api/d3d12/ne-d3d12-d3d12_heap_type) · [Microsoft resource uploads](https://learn.microsoft.com/en-us/windows/win32/direct3d12/uploading-resources)
