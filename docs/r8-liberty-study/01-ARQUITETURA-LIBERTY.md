# Renderer and execution paths

Android and Desktop below use the vendored ReXGlue tree in the corresponding pinned revisions. Abbreviations: **G** = glue/rexglue-sdk-main/src/graphics/gta4_native, **H** = glue/rexglue-sdk-main/gta4-recomp/src. Mac and Lifter are a separate PC-x86 lineage. Revision links are in [the source register](00-RESUMO.md).

## Android

```mermaid
flowchart LR
  A[Recompiled PPC title and D3D-style hooks] --> B[Validate, snapshot and retain NativeCommand]
  B --> C[Staged publication into render queue]
  C --> D[Render worker assembles frame]
  D --> E[Recorder handoff and frame slot]
  E --> F[FinishPresent, record and submit Vulkan]
  F --> G[Presenter and guest completion]
  F --> H[Submission completion and GPU resource reuse]
  D --> I[Retired CPU commands released and recycled]
```

- **Capture.** G/graphics_system.h:478 defines NativeCommand. G/graphics_system.cpp SubmitTitleCommand and ValidateAndCopyCommand take command input, derive owned draw state and retain resources. PublishStagedDrawCommandsLocked gives each staged draw a producer sequence and moves it into the render queue. State publication must preserve each consumer's ordering.
- **Assembly and recording.** RenderWorkerMain at G/graphics_system.cpp:6316 consumes batches. SwapAssemblyFrame exchanges assembly storage. FrameRecorderMain at :7446 takes a pending job under a mutex, releases the mutex before FinishPresent and marks the recorder free afterward. RecordNativeFrame/PublishFrame perform the recorder-side graphics preparation, Vulkan encoding and submission. A recorder job slot and frames queued by the guest are separate bounds. The cvar defaults to two in code and Android default_args.txt requests three.
- **Lifetime.** NativeCommandPool and NativeCommandRetirer in G/native_owned_commands.h control CPU-side object reuse and release. GPU lifetime is a separate obligation. CompleteNativeFrameSlot takes a submission ID, checks the frame slot state and waits through the tracker before reusable arenas are reset. RetireNativeTextureImage/ReleaseRetiredTextureImages and descriptor retirement handle resources that can still be referenced by submitted commands. A timeout bounds a stall but cannot prove completion. Keep guest-visible progress distinct from physical GPU retirement.

## Desktop

H/gta4_native_hooks.cpp CaptureNativeCommand builds records for title command lists. PublishCachedNativeCommandList stores a shared immutable list, ReplayCachedNativeCommandList walks it and SubmitCapturedNativeCommand resolves replay state, including nested commands and masks. SubmitNativeCommand hands work to the native graphics boundary. G/graphics_system.cpp RecordNativeFrame at :25821 encodes the native frame, with the call at :33114 in the frame publication path. A cached title command list differs from the renderer-owned queue element. The tree also contains Vulkan, Metal and generic D3D12 deferred command machinery. Their presence does not imply the GTA IV native route uses the generic D3D12 command processor. The Android FrameRecorderMain symbol was absent from this pinned Desktop source in the targeted comparison.

## Mac and Lifter

Mac CMakeLists.txt and X86RECOMP select the matching x86recomp runtime. PC x86 code is lifted to C++, compiled for the host, and invokes a D3D9-facing runtime. Lifter src/runtime/gfx/metal_device.mm DrawShader encodes state/shader draws, uses Metal shared-buffer geometry when streams meet bounds, and falls back to copied data. Present commits work. The completion handler and frame semaphore bound resource reuse. The SDL GPU alternative in gpu_device.cpp:1808 waits on the oldest outstanding fence when exceeding its in-flight cap. These paths give independent examples of allocation and lifetime discipline. GtaRecorder is an Android/ReXGlue concept.

[Android implementation](https://github.com/niezov/LibertyRecompAndroid/blob/bc5e88607636a96f7c4ab6244b6f96e215fc384d/glue/rexglue-sdk-main/src/graphics/gta4_native/graphics_system.cpp) · [Desktop capture](https://github.com/OZORDI/LibertyRecomp/blob/516c4b8f7dd890e0b0fc4f7aaec3c05d346ef2cf/glue/rexglue-sdk-main/gta4-recomp/src/gta4_native_hooks.cpp) · [Lifter Metal backend](https://github.com/Awis13/x86recomp/blob/94d677cb5347886ca95f2a0b63f505468d90b2ab/src/runtime/gfx/metal_device.mm)
