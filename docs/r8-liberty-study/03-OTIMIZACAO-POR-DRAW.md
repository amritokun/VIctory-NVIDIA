# Removing repeated per-draw work

Android's PORTING §4 identifies batched publication, coalesced state, command recycling, memoized bindings, pipeline reuse and fewer walks. G/graphics_system.cpp PublishStagedDrawCommandsLocked, BindCommonDrawState, BindNativeVertexBuffer and GetOrCreateDrawPipeline are the corresponding capture/recording boundaries. G/native_owned_commands.h separates a pooled command from the lifetime of referenced GPU objects. Texture protection has both dense retained generations and an overflow scan fallback in QueueTextureProtectionLocked. These mechanisms attack traffic and data ownership as well as Vulkan API calls.

| Mechanism | VIctory opportunity |
| --- | --- |
| Latest state travels with consumer | Within a thin chunk, remove a superseded setter if there is no intervening draw, dispatch, clear, copy, query, barrier, indirect or state observation. Preserve call-time outputs and object retain behavior. Distinguish graphics and compute state. |
| Prepared binding memo | Cache binding preparation across draws, with full equality on root range, heap identity and content generation, resource and alias generation, plus dynamic slot/host heap validity. Repeated bind commands and repeated preparation are separate costs. |
| Pipeline reuse | Keep current pipeline caches. Measure redundant key construction or repeated root/PSO reconciliation on warm runs before adding a second cache. A PSO alone cannot prove which heap slots are live. |
| Pooling/locality | Reuse bounded scratch and command memory once no reader retains it. Size by measured occupancy and high-water marks. Track allocation bytes and reservation footprint so faster loops do not hide memory pressure. |
| Fewer command walks | Build a compact immutable summary while reading each ordered segment, then feed refresh, descriptor and hazard consumers. Coalesce duplicate requests until a producer or ordering boundary invalidates them. |
| Indexed and UP merging | Android RecordPrimitiveUpBatch and G/graphics_system.cpp:36081 show narrow adjacent runs. VIctory should start by preparing a run once while emitting each original draw. Actual fusion requires primitive/invocation IDs, topology, instancing, queries, blend/order, UAVs, predication and all bindings to remain equivalent. |

Android reports an 85% texture capture memo hit rate and a combined reduction from about 32 to 17 ms per thread in heavy views. Those figures do not isolate individual optimizations and do not predict Windows timing. Prefer eliminating refreshed ranges and descriptor preparation to shaving indirect-call overhead. The RTX 4070 microbenchmark found ~33 µs for 3,400 mesh indirect calls. Compare equivalent runs using per-stage work counts and exclusive service time.

[Android graphics implementation](https://github.com/niezov/LibertyRecompAndroid/blob/bc5e88607636a96f7c4ab6244b6f96e215fc384d/glue/rexglue-sdk-main/src/graphics/gta4_native/graphics_system.cpp)
