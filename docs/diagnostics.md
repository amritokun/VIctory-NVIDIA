# Frame diagnostics

Switches for finding out where a frame's time goes, in particular the hangs of
a quarter second at a present (2026-11, RTX 5090: the chain of waits ended in
`victory-relay` waiting on the host fence, and what it waited behind was
open). They exist in diagnostics builds only:

```
cargo build --locked --profile diag -p victory --features diagnostics   # target\diag\victory.exe
```

A release build has none of this: the timeline and its detail switches are
compiled out with the `diagnostics` feature, and the file trace's check is
`false` at compile time, so nothing is read, wrapped or written.

## The timeline and its detail

All of these add events to a timeline (`VICTORY_TIMELINE`, described at the top
of `crates/victory-gpu/src/timeline.rs`) and do nothing without one. Each is
off unless its value is exactly `1`.

| Switch | What it adds |
|---|---|
| `VICTORY_TIMELINE=<s>[+<s>..],<frames>,<file>` | One capture per time, each in a file of its own: `timeline.001.json`, `timeline.002.json`, ... (one time: the file as named), and beside each the text summary (`.txt`). Up to 600 frames a capture. A file that exists is never replaced: the capture says it could not be written. |
| `VICTORY_WAKE_DIAG` | Waits of 10 ms or more on one handle (`WaitForSingleObject[Ex]`) and the signals (`SetEvent`, `ReleaseSemaphore`, `ReleaseMutex`) of a handle some thread waited on, as calls of their own: result, last error, the calling thread's stack (`cat: wake-detail`). The summary's wake links stay guesses: a handle's value can be reused, and the summary says so at its top. |
| `VICTORY_FENCE_DIAG` | Each set of a console fence: lock, store (with the value seen before) and wake, timed apart, with the caller's stack (`cat: fence-detail`; at most 10,000 sets a capture). |
| `VICTORY_HOST_FENCE_DIAG` | The host queue's signals of its fence and the relay's and late helper's waits for it, step by step: the value before, queue, fence, target and event, `SetEventOnCompletion`'s and the wait's outcome, the thread's kernel and user CPU time across the wait (slept or spun), the value after (`cat: host-fence-detail`; at most 30,000 events). |
| `VICTORY_SAMPLE_ALL` | Every thread of the process is sampled (one per 2 ms step, the list renewed each second), instead of the title's submitting threads alone. |
| `VICTORY_SAMPLE_TIDS_FILE=<file>` | Only the threads named in the file (decimal ids, comma or space separated, at most 16), read again every 250 ms so they can be written in while the game runs. An empty or invalid file samples nothing. |
| `VICTORY_SAMPLE_REGISTERS` | With `VICTORY_SAMPLE_TIDS_FILE`: RAX to RDX, RSP and RFLAGS of each sample's thread context (`cat: register-snapshot`). |

A sample of these two samplers reads the stack after the thread runs on, so
its words are a guess, not an unwind; the JSON says so (`stack_kind`).

The timeline's GPU timestamps run out on long captures; a warning says when.

## The file trace

| Switch | What it does |
|---|---|
| `VICTORY_FILE_TRACE` | Which files the title opens (the functions `victory-hle`'s `files` binds, DirectStorage, save blobs) and which parts of them it reads and writes, as runs of requests. Paths, access, sizes, offsets, times and threads only: no file content. |
| `VICTORY_FILE_TRACE_FILE=<file>` | Where the tab-separated trace goes; else `file-trace.tsv` in `VICTORY_DIAG_SESSION`, else in the current folder. Never inside the repository: `scripts\play-foxhound.ps1` starts the game from the repository's folder, so the switch alone is refused there (a warning says so, nothing is traced). |
| `VICTORY_DIAG_SESSION=<folder>` | A diagnostic run's folder (set by `START_FRAME_DIAG.ps1`). |

The line format is at the top of `crates/victory-hle/src/modules/file_trace.rs`.
With diagnostics, `WriteFile` is bound to a pass-through for the trace; a
release build leaves it to the host.

## START_FRAME_DIAG.ps1

Starts the diagnostics build through `scripts\play-foxhound.ps1` in a run folder
of its own (default `%LOCALAPPDATA%\victory\frame-diag-runs\<id>`, `-RunsDir`
for another; never inside the repository): a checked copy of the save data
(`-SaveData`, else `VICTORY_DATA_DIR`), the DLSS5 feeder's runtime for the
feeder render path (`-FeederDir`, else `VICTORY_FEEDER_DIR`, else
`experiment-feeder\runtime`; `-RenderPath standard` for the usual start), an
empty shader cache (`-CacheDir` for another), its settings file, the log and
everything the switches write.

```
.\START_FRAME_DIAG.ps1 -Check -SaveData D:\victory-data\data
.\START_FRAME_DIAG.ps1 -GameExe D:\MyDump\game.exe -SaveData D:\victory-data\data -WakeDetail -HostFenceDetail
.\START_FRAME_DIAG.ps1 -GameExe ... -SaveData ... -SampleTargets -MonitorRegisters
```

By default twelve captures of 600 frames, from 60 s on, every 10 s
(`-AfterSeconds`, `-Frames`, `-CaptureCount`, `-IntervalSeconds`). The detail
switches above are `-WakeDetail`, `-FenceDetail`, `-HostFenceDetail`,
`-SampleAll`, `-SampleTargets` (with `-MonitorRegisters`) and `-FileTrace`.
