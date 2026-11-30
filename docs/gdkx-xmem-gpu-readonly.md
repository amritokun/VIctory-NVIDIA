# Preserve GPU read-only XMem allocation types

The GDKX `XALLOC_ATTRIBUTES` reference supplied for this work distinguishes the GPU access permissions of memory types from the CPU cache policy. `GRAPHICS_WRITECOMBINE_GPU_READONLY` (type 2) and `GRAPHICS_CACHEABLE_NONCOHERENT_GPU_READONLY` (type 4) can be written by the CPU and read by the GPU.

The Windows default allocator now carries that GPU permission into the existing virtual allocation path. Windows still gives the title writable, write-watched CPU memory. The renderer can omit the read-only pages from the potential writes it tracks for shader UAV views. This avoids scheduling copy-back bookkeeping for those pages, including when a view spans both read-only and writable pages. Reprotection and release use the existing range cleanup. Custom allocator hooks and explicit GPU copy destinations keep their current handling.

This patch does not change heap placement. The previous RTX 5060 bandwidth measurement motivates a future `GPU_UPLOAD` experiment, which also needs a way to handle mapping and protection changes. To isolate this change in play, compare with its parent using the same start and settings. Record whether types 2 and 4 actually back host copies, the `VICTORY_GPU_RO_SKIP` clipped bytes, submission time, and stale-copy warnings before claiming a gain.
