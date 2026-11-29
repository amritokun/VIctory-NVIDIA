# VIctory comparison

VIctory runs the title's native x86-64 and translates D3D12.X and RDNA2 shaders. Liberty's PPC and x86 lifting widen what their authors can change about CPU execution and give the renderer title-specific capture points. VIctory's general API and arbitrary native memory access require more conservative lifetime and memory proofs.

| Boundary | VIctory implementation | What can transfer |
| --- | --- | --- |
| Capture and command representation | list/thin.rs:1–28 serializes arguments into word chunks, takes call-time values where needed and translates detached work on internal lists. list.rs:557,646 detaches parts/lists. | Reuse immutable command summaries, not Liberty's full NativeCommand layout. Track memory observed at list call versus execution separately. |
| Worker pipeline | queue.rs:786 and queue/behind.rs:1–24 preserve queue-local order while serving ready work. The thin path hands over chunks before list close and can work on several lists. host/aside.rs:1–12 runs a descriptor walk beside capture. | Real overlap exists in design. Queue depth, joins, hazard checks and ordered host.rs:8649 publication can still put migrated work on the critical path. Instrument queue/worker/GPU timelines. |
| Backpressure and lifetime | host.rs:800,817 contains retirement paths. draw.rs:744 retires tables and host/send.rs:215,243 pools send memory. | Separate CPU command retirement from GPU allocator, descriptor and resource reuse. Do not replace submission fences with a frame index. |
| Resource preparation | shadow.rs:6186, host.rs:12434,12556,12778 and host/card_steps.rs:341,496 refresh, sift and plan around pending writers. | Produce one proof per valid ordered range and reuse it. A command frame is too wide for uncaptured native writes. |
| Pipeline and bindings | draw.rs:2627 and :2019, descriptor/host.rs, pipeline.rs:254,1270 and pipeline/library.rs already bind/cache native state and PSOs. | Measure repeated preparation after current hits. Extend cache scope only when descriptor version, root compatibility and underlying resource state are proved. |

An A/B must trace capture, worker start/finish, time waiting for input, joins, ordered publication, GPU starvation, completion and displayed frames. A shorter title caller duration with unchanged submission throughput is moved work. Reduced queue starvation with unchanged CPU service is useful overlap. Higher frame latency or a deeper queue without higher throughput is buffering. Incomplete producer/consumer dependencies can turn better overlap into stale memory.

The preceding twelve-document study is the dependency map: architecture and crosswalk (01–02), CPU/coherence (03–04), GPU/slow mode/residency (05–07), additional opportunities and budget (08–09) and implementation/validation (10–11). The RTX 4070's historical 45–56 ms submission, ~48 ms GPU and 85–89% no-copy refresh share motivate R8. None establishes the current bottleneck. The earlier unsuccessful copy-queue and page-ownership experiments remain controls.

[Prior architecture](../research/rtx4070-30fps/01-ARQUITETURA-ATUAL.md) · [Prior validation](../research/rtx4070-30fps/11-EXPERIMENTOS-VALIDACAO.md)
