# Stable window reuse and low-memory observations

Based on `v2026.11.29.01`, tested on Windows with an RTX 3050 Laptop GPU
(4 GB dedicated memory), 32 GB system RAM, an SSD for caches and an HDD for
title data. These are local exploratory observations, not a controlled
performance benchmark. No title data or runtime captures are included.

## Problem and change

Loose buffer copies are named by aligned title-memory ranges. A smaller
`VICTORY_WINDOW_KB` reduces padding but can create many overlapping copies.
Transient draws already have a path that can take an existing covering
window. Descriptor-bound views need a stable choice: refreshing a different
buffer later would leave the buffer shown by an existing descriptor stale.

`VICTORY_WINDOW_REUSE=1` lets a first known-length descriptor lookup reuse
the smallest existing window in its 4 MiB cell that covers the **entire
aligned named range**. A separate bounded table remembers that choice.
Later exact or smaller windows do not change it. Existing exact windows
are also retained. The table stores keys only, so it does not keep copies
alive. Target removal prunes aliases while holding the window-table lock;
the existing Arc, descriptor-reference, idle-time and frame checks still
govern release. At 16,384 live aliases a new request falls back to normal
allocation rather than losing an established mapping.

The switch defaults to off. Unknown-length root views retain their normal
reach. The experiment is disabled with growing-window or tail modes, which
have separate replacement rules. It does not enable omitted rendering
passes, evict live descriptors, or change shader translation.

The choice is fixed for the process lifetime. Builds with `diagnostics` or
`ab` disable reuse when `VICTORY_AB` names this switch: changing it while descriptor
slots still exist could redirect their refreshes to a different buffer.
Compare separate processes instead. This guard was added after gameplay;
the recorded release run did not use live A/B switching.

For `victory play`, pass the switch explicitly with `--set`; that command
clears environment settings outside its allowlist:

```text
--set VICTORY_WINDOW_KB=1024 --set VICTORY_WINDOW_REUSE=1
--set VICTORY_COPY_CENSUS=1 --set VICTORY_DROP_REASONS=1
```

Keep the same executable, settings and separately cloned starting state
for a reuse-off comparison. Compare the same camera views and actions, not
just the same elapsed time after launch.

## Measurements added

The opt-in copy census separates title buffers, loose windows, exact views
and replaced windows. It reports logical sizes, buffer widths, retained
references, snapshot capacity and several range-use indicators. These
indicators overlap and must not be added together. They are not physical
GPU residency. The census uses try-locks and does not clone strong
references; busy tables produce incomplete samples.

Window coverage reports the union of logical ranges and duplicate logical
coverage. Reuse reports live aliases, cumulative bindings made, allocation
request bytes avoided and capacity fallbacks. Cumulative avoided bytes are
**not** live memory saved; compare live allocation and process/OS samples.

Skipped rendering requests now have bounded reason collection in opt-in
release builds. Logged reasons are the top 40 from sampled reporting
intervals, not every request from the run. A request may represent a draw
or dispatch, and its count does not measure missing objects or pixels.
The overlay no longer attributes every skipped request to unsupported
shader translation.

GPU pipeline timing now records every binding transition, including
`A -> B -> A`, while retaining each COM object only once. Previously the
second A interval could be charged to B. Query-ring overflow is reported
so an incomplete timing sample can be identified. Optional compute-shape
tracing is bounded and counts recorded commands, not GPU executions.

## Observations before stable reuse

Two completed 20-minute exploratory runs compared the existing 4 MiB and
1 MiB window settings. They used evolving caches and different diagnostic
builds, and the player did not follow a recorded identical route.

| Measure | 4 MiB windows | 1 MiB windows |
| --- | ---: | ---: |
| End loose-window logical allocation | 3,982 MiB | 3,089 MiB |
| End loose-window count | 655 | 1,720 |
| Peak process private memory | 19.44 GiB | 19.84 GiB |
| End process private memory | 19.37 GiB | 18.67 GiB |
| End available physical system memory | 2.05 GiB | 3.88 GiB |
| Final five-minute throughput | 3.17 FPS | 2.67 FPS |

The end-window reduction was 893 MiB (22.43%), but the peak process memory
did not improve and the later interval was slower. Early/middle elapsed
intervals were faster; scene differences prevent attributing those changes
to the window setting. The player reached interactive prison conversations
and perceived fewer missing objects. That is qualitative feedback, not
proof of rendering correctness or an objective image-quality comparison.

Of 542,329 skipped requests in the newer run's logged samples, 542,235
were attributed to intentional omissions and 94 to pending compilation.
Intentional categories included ray-tracing hit shading without a built
acceleration structure, its disabled builder and explicitly excluded
passes. No translation failures were reported in these samples. This does
not prove that none occurred elsewhere, or that all omissions are correct.
Blindly enabling these passes is not supported by this evidence.

## Completed stable-reuse run

The opt-in run reached its 20-minute limit and exited. The player reported
5–6 FPS in prison, better scene loading, and a visible weapon where an
earlier run showed a threatening empty hand. They also reached a robbery
memory sequence, picked up cash, and completed a confrontation requiring
repeated button presses. The immediately preceding run did not reach that
sequence; an older run did, with much of the room and people missing.
These observations support continuing the experiment but do not establish
that buffer reuse alone caused the improvement.

| Measure | Stable reuse enabled |
| --- | ---: |
| Cumulative reuse bindings created | 1,019 |
| Live alias bindings at the final sample | 628 |
| Cumulative allocation request bytes avoided | 1,059 MiB |
| Alias-capacity fallbacks | 0 |
| Final loose-window copies | 2,408 |
| Final/peak loose-window logical allocation | 5.51 GiB |
| Final union of copied window ranges | 3.38 GiB |
| Final duplicate logical coverage | 2.13 GiB |
| Peak process private memory | 21.38 GiB |
| End process private memory | 21.15 GiB |
| Minimum sampled available physical RAM | 0.80 GiB |
| Final five-minute throughput | 3.57 FPS |
| ERROR-level log entries / failed seed-copy reports | 0 / 0 |
| Missed GPU timestamp pairs | 0 |

The 1,059 MiB is a cumulative sum of allocation requests avoided, **not**
1,059 MiB of measured live-memory saving. Total memory increased compared
with the preceding run, which ended earlier in the game's progression.
Most final copies were still held by descriptors or other references;
only about 52 MiB met the census's five-second/four-frame idle indicator.
This does not justify freeing buffers still used by GPU work.

There were 44 new pipeline compilations, versus 162 in the preceding run;
the cloned cache was warmer. The first several minutes also spent much
more time in menus/loading. Neither whole-run FPS nor fixed elapsed-time
windows provide a matched-scene comparison. The player's prison FPS and
the lower final-five-minute throughput describe different portions of play.
One census sample missed a busy table. Of 936,285 skipped requests in the
logged reason samples, 936,221 were intentional omissions and 64 were
pending compilation; the sampling limitations above still apply.

Decision: retain stable reuse as an **opt-in experiment**, with no default
change and no claim of a net memory or FPS improvement. A controlled
reuse-off/on comparison in the same prison views is still needed.

## Validation and current status

Five synthetic regression tests cover full-range containment, stable
descriptor mapping, non-owning aliases and target removal, capacity
fallback, and overflow/cell boundaries. The GPU library checks passed with
920 tests in the main serial run and one test in a separate process; 57
tests remained ignored. The separate test,
`places_written_after_sending_are_learned`, has an existing process-global
state interaction in the combined suite. This is not an unfiltered CI pass.

Two pre-existing diagnostics-build blockers were also repaired: the MiB
formatter was out of scope in the heap report, and a local submission
timer hid the GPU timing function. These changes can be reviewed separately
from the experiment.

The release executable and diagnostics-feature check both built successfully.
Existing compiler warnings remain. The full repository asset-policy scan
reports a long literal run in the unchanged
`crates/victory-loader/src/heap_sites/frame_users.rs` (its Git blob matches
the base commit). Check the proposed files separately with the staged
policy check; do not describe this branch as passing all repository CI.

After gameplay, a measurement-only correction made the coverage union
exclude in-place ranges, matching the census's logical-copy total. The
tested run had zero in-place bytes, so its recorded coverage is unaffected;
buffer-reuse behaviour is unchanged. All 25 window tests passed again.
The executable used for gameplay is kept separately from the final build.

Keep the experiment opt-in until matched-scene runs establish rendering
correctness, live-memory reduction, copy traffic, and late-frame GPU/CPU
cost. Reduced allocation requests alone are not enough to justify a
default change.
