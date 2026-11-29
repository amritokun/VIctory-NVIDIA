# Architecture at the audited HEAD

References below point to the audited tree. GPU paths are relative to crates/victory-gpu/src unless specified. **Code** means the path exists at HEAD, **inference** means a consequence to check at runtime, **historical** means a report observation and **unknown** means the checkout cannot answer it.

```mermaid
flowchart TD
  A[Native title CPU stores] --> C[Windows title VA and section-backed aliases]
  B[DirectStorage read and decode workers] --> C
  C --> D[Write watch, guard events, explicit write and remap notifications]
  E[Title lists and descriptors] --> F[Close or detach lists and resolve dependencies]
  P[Container decode, shader translation and PSO cache] --> E
  D --> G[Ordered submit preparation and range refresh]
  F --> G
  G --> H[Snapshot dirty runs and stage uploads]
  H --> I[DIRECT queue, helpers, title draws and compute]
  I --> J[Signal submitted fences]
  I --> K[Compare, hash and prefetch]
  J --> L[Relay readback and merge]
  K --> L
  L --> C
  I --> M[Compose and upscale]
  M --> N[Swap-chain Present]
```

| Stage | Code anchor and ordering |
| --- | --- |
| Load | apps/victory/src/run.rs, execution path. victory-loader prepares/maps/binds and starts native x86-64. HLE imports dispatch console calls. |
| Physical/virtual | victory-hle/src/modules/xmem.rs:645,888,894,1084,1796, section-backed 64 KiB physical allocations and views. Remap coordinates affected views with GPU watch. Distinguish virtual address, allocation lifetime, section offset and 4 KiB tracking subpage. |
| GPU address | memory.rs:1–60, raw-address directory, 64 KiB entries, arena/shadow selection and fault notes. Missing raw GPU accesses may produce zero/drop stores before the next frame. These are distinct from CPU protection faults. |
| CPU dirty evidence | watch.rs:565,1095,2506,3220,3301,3598, write-watch collection, alias bookkeeping, explicit I/O writes and remap interlocks. Native stores without callbacks require observation at a valid epoch. |
| Buffer and texture resources | shadow.rs:175,514,750,6186,7663 and host.rs:12629. Buffer shadows may have a CPU and card side, a mapped backing or an address window. Textures add staging and layout conversion. Render-target/tiling cases need their own ownership proof. |
| Descriptor translation | draw.rs, descriptor/host.rs and descriptor/slots.rs:86,143. Host views and dynamic slots survive until GPU use retires. host/aside.rs:27,55 runs a heap pass off-thread and joins at close or submit. |
| Command lists | list.rs:1045,2799,3622, console entry points for barriers, indirect and grouped barriers. Host lists are DIRECT. Logical title queue kind remains available to the scheduling probe. |
| Submit | queue.rs:786 and queue/behind.rs:1–24, title caller or opt-in worker. host.rs:8649, ordered submit, pending writer handling and prepare/execute/signal. host.rs:12434,12556,12778 schedules/sifts refreshes. |
| Transfers | shadow.rs:1078 and host/send.rs:215,331,485. Dirty ranges become submission-owned copies or scatter writes, with pooled upload backing. host.rs:7017 and host/upq.rs:109 optionally add COPY bounce and fence handoff. |
| GPU and dependencies | queue.rs:983,1022 and host.rs:8433,9095,9152. Separate logical fence waits, GPU signal completion, relay visibility and eventual resource reuse. host/two_queues.rs:1–45 plans a hypothetical compute split. |
| Readback | host.rs:5911,7547,7832 and shadow.rs:4198. Relay fetches and merges while preserving more recent CPU bytes. host/card_steps.rs:77,341,496 can move consumers behind pending writers onto the GPU. |
| Residence | host.rs:469,557,15445,15642, residency.rs:298 and shadow.rs:750,4899. Allocation caps, host commit pressure, local/nonlocal budgets, deferred residency and idle retirement serve different purposes. Budget is aggregate, not proof of migration of a given resource. |
| Pipelines | pipeline.rs:254,1270, shader_cache.rs and pipeline/library.rs. Pipeline creation translates supplied containers and consults translation/PSO caches; cold and warm paths need separate timing. Shader emitter enters at victory-shader/src/emit/mod.rs:570. |
| Streaming | victory-hle/src/modules/dstorage.rs:1954,2138,2167,2442,2503,2568. Queue submission, file reads, zlib then BCPack, guarded destination and physical page writes. Completion must follow output visibility. |
| Presentation | queue.rs:1242, host.rs:14348,14363,14785, host/pacing.rs:19. Present resolves placement/composition and configured upscale path, uses DXGI Present and records interval/outcome. Measure unique displayed frames and queue depth. |

Synchronous boundaries include dirty evidence collection, remap exclusion, pending-writer conflict handling, joins for missing descriptor/refresh results and ordered queue publication. Relay, storage, descriptor work and optional submission lane overlap independently until a consumer depends on their result. Repeated refresh candidates, shadow overlap and repeated heap visits are redundancy candidates. Their frequency and cost are runtime questions.
