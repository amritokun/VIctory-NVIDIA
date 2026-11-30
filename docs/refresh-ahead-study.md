# Taking work off the submitting thread: a study

Study only, no production code. Base: `tools/bench-summary` (80efdb7) = release v2026.11.27.9 + `scripts/bench.py`.
Machine: Ryzen 5 9600X (6 cores / 12 threads), RTX 5060 8 GB, 16 GB, Windows 11.
Log: `victory-nvidia-play-20261128-021001-14692.log` (Series S, DLSS quality, frame generation x2, `VICTORY_TEXTURE_POOL=0`).

## 0. In one paragraph

The submitting thread (`VICTORY_ASYNC_SUBMIT`) is the frame: in the world it works 53 ms of a 56 ms frame, and
the card is busy 2.4 ms. The largest part is the **refreshes of buffer host copies** (14.7 ms in the world, 41 ms
in the new area at 02:17-02:18, up to 244 ms in one bad second). They already run on the kept helper threads, but
the thread waits for them inside the submission. Each submission waits about 10 deep in the line before our thread
prepares it, about a third of a frame. During that wait the bytes it reads are final, as the title sees it
(`queue/behind.rs:23-31`). **Recommendation: refresh at the title's submit, on helper threads, while the
submission waits in the line (`VICTORY_REFRESH_AT_SUBMIT=1`).** The submission then finds those pages already
taken and only does the cheap "nothing new" check. GPU detiling (#36) and copy-queue uploads (#60) target parts
that are small in this log. The no-op-check PRs (#318, #614, #126) and #501 cut parts that the recommendation
leaves in place, so they come first or alongside it.

## 1. The submitting thread's path, today

From the title's submit to the host's `ExecuteCommandLists`. The parts are the slots of `SPLIT`
(`crates/victory-gpu/src/host.rs:8258`). They are printed by `submit_split_line` (`host.rs:8319`) as
"preparing per frame, the submitting thread". All of them happen inside `Host::submit` (`host.rs:5954`), reached
from `send_late`/`execute_late` (`host.rs:5623`, `5653`) on the behind thread (`queue/behind.rs:267` `serve`).

### 1.0 Before the submitting thread

| Step | Where | Thread | Note |
|---|---|---|---|
| Title records lists | `list/thin.rs:699` `translate` | **`VICTORY_THIN` threads** (146-240 ms/frame summed over all threads) | `Step::Refresh` / `Step::GpuWrite` / `Step::Copy`… are pushed into the host list's `Deferred.copies` during translation (`host.rs:7600` `defer_refresh`, `7622` `defer_gpu_write`), under the list's `deferred` mutex (`host.rs:7532`). |
| Title submits | `queue/behind.rs:840` `submit` → `thin::submitted` (`list/thin.rs:332`) closes the lists, `LANE.push` | title thread | Returns at once. Median 10 submissions already in the line, at most 34 (log line `queue::behind`). |
| Heaps' records asked at the title's submit | `heap_marks` (`VICTORY_HEAP_SYNC_AT_SUBMIT=1`) | descriptor helper threads | 12-15 ms of work per frame done off the critical path. The thread waits 0.1-0.2 ms for it. **This is the pattern this study proposes for refreshes.** |
| Textures picked by index | the texture pass (`draw.rs`, `texture.rs`) | pass threads | 489 ms per 5 s in the world (about 5 ms per frame), 1.9 s per 5 s in the new area. Not on the submitting thread. |

### 1.1 Inside `Host::submit` (in order)

| # | Part (SPLIT slot) | Code | Depends on | Already on helpers | Locks |
|---|---|---|---|---|---|
| 11 | waiting for the submission lock | `host.rs:5961` | the previous submission's copy-back | — | `Host.submitted` (one submission at a time, from preparation to sending) |
| — | heaps' records begun first | `host.rs:5978` (`VICTORY_HEAP_SYNC_FIRST=1`), `descriptor.rs:265`/`334` | title heap pages at submit | yes: descriptor sync threads | descriptor heaps' own locks |
| 12 | planning steps done on the card | `host.rs:5987` `card_steps` (`host/card_steps.rs`) | flights' declared writes (`line().written`) | no | `line()` |
| 13 | waiting for flights | `host.rs:5991-6008` (`late_blocked` `host.rs:3202`, `relay_wait`, `settle`) | **fences**: flights whose writes this submission reads | the relay/land threads land them (`land.rs`) | `line()` + condvar |
| 14 | heaps' records and the sweep | `host.rs:6013-6079` (`sweep`) | nothing in the air | — | sweep's tables |
| 8, 0 | asking the write watch (finding what to ask, then asking) | `host.rs:6088-6103`: `Batch::copy_spans`, `watch::ask_once` (`watch.rs:543`) → `ask_ahead` (`watch.rs:328`) + `ask_rest` | **title memory at submit time** (kernel dirty bits, reset by the asking) | no (`VICTORY_ASK_EARLY` thread exists, `watch.rs:413`/`461`, off; #127 moves it beside part 12) | journal `RwLock` (`watch.rs:153`/`160`), `Asking::hold_all` (`watch.rs:237`) |
| 1 | title bytes under flights' writes | `host.rs:6104-6125`: `stale_under_flights` (`host.rs:3460`/`8793`), `settle_stale` (`host.rs:5918`) | flights' pending shader writes + title memory | no | `line()`, `Shadow.pending` |
| 2 | **the lists' steps**, which contain: | `host.rs:6128-6149` | | | |
| 2a | refreshes ahead of writes / in front | `Batch::refresh_front` `host.rs:8869`, `refresh_ahead` `host.rs:8953` | title memory at submit; journal | **yes**: `shadow::wide_each` (`shadow.rs:1775`) on `victory-wide-*` threads (`shadow.rs:1650`), 3/8 of logical CPUs = **4 threads here** (`shadow.rs:1641`); the submitting thread waits for the last one | `Workers.jobs` mutex; per copy `Shadow.pending`, `Shadow.copied` (held during the copy, `shadow.rs:4283` `copy_stale`), `Shadow.ranged`; journal read lock |
| 2b | `run_deferred`: Copy / Fill / Placed / Run / GpuWrite / Texture steps | `host.rs:8058` | title memory; a `Step::Copy` writes title memory (`copy_mapped` `host.rs:9126`) and flushes pending refreshes (`title_written`) | fills wide (`Batch::fill`), textures wide (`refresh_textures`) | `Deferred` mutex |
| 2c | flushes of refreshes (`flush_all` `host.rs:9050`, `flush_one` `host.rs:8817` before shader writes) | each copy: `Shadow::nothing_new` (`shadow.rs:4159`) then `Shadow::update` (`shadow.rs:4118`) → `update_free` → `watch::writes` → `copy_stale` → `take_all`/`take` (`shadow.rs:4460`) → `copy_mapped` (`ReadProcessMemory` or `safecopy`, `host.rs:9350`) | title memory at submit; journal numbers | wide from 4 copies; `flush_one` one at a time (0.5 ms, 186 a frame) | as 2a |
| 3 | snapshots | `shadow::take_snapshots` `shadow.rs:1806` (`VICTORY_WIDE_BACK=1`) | — | wide | `SNAPS` |
| 4 | copies in the card's memory | `host.rs:6168-6192`: `picked::declare`, `card_before` (`host.rs:4725`): `shadow::card_dirty` (`shadow.rs:677`), `send::take` (`host/send.rs:193`), records the upload list (28,000 ranges a frame in the world), `placed_copy` | CPU sides refreshed in 2 | no | `QUEUE_ORDER` (`host.rs:2949`, with the relay), `CARD_WORK` (`host.rs:2434`), per copy `card.dirty` |
| 15 | waiting for the heaps' records | `host.rs:6196-6203` `drop(heaps_synced)`, `descriptor::make_waiting` (`descriptor.rs:1526`) | the round begun above | yes | — |
| 5 | sending | `host.rs:6224-6243` `ExecuteCommandLists` + `Signal` | — | — | queue |

### 1.2 Inputs the refreshes depend on

- **Title memory as of the title's submit.** The behind module's doc (`queue/behind.rs:23-31`) states that the title
  writes no memory a submitted list reads until a fence behind it is reached. Our fences are signalled only when the
  flight has landed. So bytes read anywhere between the title's submit and our preparation are the bytes the
  console's card would read.
- **Exceptions, written by us during preparation:** `Step::Copy` (title buffer copies done at preparation), `Step::Run`
  (our steps) and landings of earlier flights. All of them tell the journal (`watch::wrote` `watch.rs:606`,
  `ask_once_end`) or the kernel's dirty bits, so a later refresh copies those pages again.
- **Flights' pending shader writes** (`Shadow.pending`). The refresh copies around them (`shadow.rs:4128-4150`), and
  `stale_under_flights` waits where the title also wrote them.

## 2. Numbers (play log 2026-11-28 02:10, ms per frame, medians)

Made by a scratch parser over the "preparing per frame", fps, behind, card-clock and texture lines (5 s windows).
"World" = fps lines with at least 2,000 draws (67 windows). "New area" = 02:17:00-02:19:00 (16 windows; 10 of them
have at least 2,000 draws).

| | World | New area | New area, at least 2,000 draws | Worst window |
|---|---:|---:|---:|---:|
| fps | 17.8 | 8.9 | 7.4 | 1.5 |
| frame | 56.1 | 114 | 157 | — |
| **submitting thread, behind line** | **53.2** | **86.8** | **91.8** | 510 (02:17:58) |
| its submissions (sum of parts) | 51.9 | 85.8 | 89.9 | 500 |
| · asking the write watch | 4.2 | 4.0 | 4.5 | 5.8 |
| · title bytes under flights' writes | 3.7 | 2.2 | 1.8 | 18.0 |
| · **lists' steps** | **22.9** | **55.5** | **56.9** | 330 |
| ·· of which **refreshes** | **14.7** | **41.0** | **41.8** | 244 (02:17:52) |
| ·· of which copies and fills | 3.4 | 4.5 | 5.6 | — |
| ·· rest (step walk, placed, textures 0.9-1.8) | ~4.8 | ~10 | ~9.5 | — |
| · **copies in the card's memory** | **7.0** | **7.7** | **8.4** | 105 (02:17:52) |
| · sending | 1.5 | 1.4 | 1.6 | — |
| · planning steps on the card | 3.6 | 2.2 | 3.0 | 13.5 |
| · waiting for flights | 2.5 | 5.9 | 4.4 | 197 (02:17:58) |
| · heaps' records + sweep / at the end | 1.8 / 0.5 | 3.0 / 0.8 | 3.5 / 0.8 | — |
| refreshes: flushes / spans / known to copy nothing / wide | 36 / 6,286 / 5,292 / 5,586 | 42 / 6,405 / 5,373 / 5,755 | | |
| fps line "copies" (buffer refreshes + copies) | 17.7 ms, 39 MB | 46.2 ms, 68 MB | 48.1 ms, 78 MB | 293 ms, 115 MB |
| fps line "textures" (on the submitting thread) | 0.9 ms, 20 MB | 1.0 ms, 20 MB | 1.8 ms, 32 MB | — |
| texture refreshes, all threads | 6.8 | 7.7 | 12.1 | 73 |
| on the GPU | 2.4 | 5.8 | 4.5 | — |
| card idle behind us ("nothing of ours queued") | 11.9 | 75.7 | 100 | 672 |
| title threads waiting at presents | 7.4 | 37.8 | 24.9 | 846 |
| card copies sent up: MB / ranges | 21.7 / 28,156 | 20.0 / 7,477 | | |
| heaps' records (helper threads) | 15.2 | 20.4 | 28.6 | 42 |

Reading:

- The thread is the frame (53 of 56 ms). Each millisecond taken off it is close to a millisecond of frame time,
  until the title's own threads become the limit (they wait 7 ms at presents, so there is room).
- **Refreshes are the part that grows in bad moments** (14.7 → 41 ms; MB 39 → 78). About 1,000 of 6,300 refresh
  spans actually copy, about 40 KB each. The wall time is about 2.7 GB/s on 4 threads, so this is not memory
  bandwidth: it is per-span and per-64 KiB-page overhead (kernel read, journal, locks, waking threads) plus the
  wait for the slowest job.
- Copies in the card's memory: 7 ms steady, with spikes to 30-105 ms in the new area (first "before" twins and
  new card buffers. "New card memory waited for until mapped" goes from about 100 to about 600 waits a second there).
- Waiting for flights has spikes to 60-197 ms in the new area: the relay waits for the card's copy-back.
- Textures are not the submitting thread's problem in this log (1-2 ms). Their cost is in the pass threads and in
  card memory ("no room, new textures wait": 7.6 GB wanted against a 5.1 GB line).

## 3. Options

Gains are on the submitting thread, in the world / in the new area, estimated from the table above, not measured.

### (a) Refresh ahead on helper threads, so the submit only consumes the result

Two ways:

**(a1) Continuous: refresh hot copies all the time.** The hot set would come from pages that submissions' askings
found written (`watch::note_hot`, as `VICTORY_ASK_EARLY` does for the asking alone). This would copy bytes while
the title is still writing them. The journal makes it correct by construction: the asking resets the dirty bit
before the read, so a write after it is copied again at submit. But it wastes work on pages that are written many
times a frame, and it competes with the title's threads. `VICTORY_ASK_EARLY` did exactly this for the asking alone
and was "none the cheaper" (run cpu-2, `watch.rs:398-400`). **Not recommended.**

**(a2) At the title's submit, while the submission waits in the line. Recommended.** When the title submits, the
lists are closed. Once they are translated, their `Step::Refresh` spans are known and their bytes are final
(§1.2). The line holds about 10 submissions (≈ 15-20 ms of lead in the world). A helper walks each submission's
steps, as `refresh_ahead` does (`host.rs:8953`), up to its first step that writes title memory, and refreshes
those copies. Our thread then finds the pages taken: `nothing_new` answers yes from the journal, without copying.

- Expected gain: most of the 14.7 / 41 ms of refreshes, minus the no-op checks that stay (≈ 2-4 ms, see (d1)) and
  minus pages written between the ahead pass and our preparation (by our own `Step::Copy`, landings and `Step::Run`;
  those are copied again). Estimate: **-6 to -10 ms in the world (≈ +12-20% fps), -20 to -30 ms in the new area**.
  The ceiling is the helper pool: 4 threads now, and the submitting thread's own `wide_each` uses the same pool.
- Correctness risks, and how phase 1 closes them:
  - *Stale bytes:* none if the submission still asks and checks at preparation as today. The ahead pass only moves
    work earlier, and anything written after its asking is copied again. The journal numbers are monotonic
    (`next_asking`), and a write noted during the ahead copy has a higher number (`watch.rs` `wrote`).
  - *Torn bytes:* the same argument. A torn read is followed by a newer write mark, so the page is copied again.
  - *Copies that shaders write* (`Shadow::written()`): an ahead copy could land in a range that a flight declared
    just after the ahead pass looked at `pending`. **Phase 1 skips them**, and every copy with `pending` ranges.
  - *Copies in the card's memory* (`carded()`): their CPU side is also written by landings (`land.rs`, `merging`
    lock) and taken by `send::take`. **Phase 1 skips them**; phase 2 adds them, read-only ones first.
  - *Two threads on one copy:* `copy_stale` holds `Shadow.copied` during its copy (`shadow.rs:4283` →
    `take_all`), but the unwatched `copy()` path takes no lock. Phase 1 only takes watched copies (`watched` is
    1 or `GUARDED`), and a `refreshing` flag on the copy makes the ahead pass skip a busy copy.
  - *The submission's standing asking:* the ahead pass must not call `ask_once`, `ask_ahead` or `ask_once_end`.
    Those manage `Journal.kept`, which is the submitting thread's state. It goes through `Shadow::update` →
    `watch::writes`, which answers from the standing asking or asks the kernel itself, as the title's own threads
    already do.
- Size: ≈ 250-400 lines: a new file `host/early_refresh.rs`, a hook in `queue/behind.rs:840`, a flag on `Shadow`,
  one log line and tests.
- PRs that go that way: **#127** (asking begun beside the planning; same idea, one step and no lead time); the
  `VICTORY_HEAP_SYNC_AT_SUBMIT` heap marks (already merged; the same idea for the heaps' records, and it works:
  0.17 ms waited for 12-15 ms of work).

### (b) GPU detiling / compare (#36), with the card about 90% idle

- #36 (`VICTORY_GPU_DETILE`, +1,108 lines) detiles texture uploads on the card. **On this log the textures on the
  submitting thread are 0.9-1.8 ms**, and texture refreshes on all threads are 7-12 ms, mostly in the pass
  threads. Gain for the submitting thread: **≤ 1-2 ms**. It does help the pass threads and streaming, with less CPU
  reading and detiling.
- Risk: it adds pooled card-resident linear UAV buffers (`SPARE_LINEAR`) on a card that is already past its line
  ("7591 MB against a line of 5140 MB") with the pool off because of an out-of-memory crash. **Not now on this 8 GB
  card.** Correctness: a byte-exact WARP test exists.
- GPU *compare* already exists for copies in the card's memory: 344 compare passes and about 200 hash passes a
  frame. **#501** (`VICTORY_LAZY_COMPARE_MB`, `VICTORY_LAZY_NARROW`) narrows those passes and cuts "planning steps
  done on the card" (7.4 → 1.7 ms on its author's machine; 3.6 ms here). Trade-off: a piece that shaders write for
  the first time reaches title memory about 2 frames late.
- A GPU compare of *buffer* refreshes (send the whole page and let the card diff) would trade CPU time for
  PCIe bytes. The CPU cost here is per span, not per byte, so it is not worth it before (a2).

### (c) Copy-queue uploads (#60)

- #60 (`VICTORY_UPLOAD_QUEUE=<MiB>`) moves big snapshot uploads to a copy queue. Its own measurements found **no
  frame-time gain** on two machines (281 → 278 ms; worse P99 on a 3070).
- On this log the card is not the limit. The cost of "copies in the card's memory" is **CPU time recording 28,000
  ranges** and taking bytes (2.2 ms `send::take`). A copy queue does not remove recording. **Low priority.**

### (d) Other parts found in the code

- **(d1) The no-op checks:** 5,300 of 6,300 spans a frame are "known to copy nothing" and are still each a job on
  the wide pool, with per-item atomics and locks (`flush_all` `host.rs:9050`, `refresh_front` `host.rs:8869`).
  **#318** (journal read guard per chunk, atomic fast paths), **#614** (the same, plus lock-free `copied`, refresh
  spans merged on the THIN threads, AVX2 in `take`) and **#126** (`VICTORY_WIDE_CHUNK`, fewer wake-ups). All are off
  by default, CPU-only, and leave the output unchanged by construction. They are complementary to (a2): (a2) moves
  the copies away, and these make the checks that stay cheap. **#614 overlaps #318** (same `JournalRead` /
  `pending_any`); test one of them, not both stacked. Gain: 2-5 ms in the world (guess).
- **(d2) More helper threads:** `wide_threads()` = 3/8 of 12 = 4 here (`shadow.rs:1641`). `VICTORY_WIDE_THREADS=6`
  can be tried without code. (a2) also needs helpers, and the title waits 7 ms at presents, so there are free
  cores.
- **(d3) Waiting for flights** (2.5 ms; spikes to 197 ms) and **title bytes under flights' writes** (3.7 ms): the
  relay's copy-back. #501's `LAZY_NARROW` reduces how often flights block a submission.
- **(d4) The asking** (4.2 ms): **#127** (`VICTORY_ASK_FIRST`) overlaps it with the planning; (a2) also makes it
  cheaper, because the kernel finds fewer dirty pages to reset (about 1.4 µs each).
- **(d5) Card memory creation on the critical path:** "new card memory waited for until it is mapped" (60,600 waits,
  8.6 s since the start, the longest 44 ms) and the spikes of copies in the card's memory in the new area.
  Creating the "before" twins and upload buffers ahead, or on a helper, is a separate study.
- **(d6) Mapping-lock PRs #59 / #87:** they target lock waits in texture refreshes and streaming. Here the
  submission-lock wait is 0.0 ms in the world and texture refreshes are small on this thread. #87 may help the
  load spikes (its author measured 202 → 23 ms of lock wait in streaming). Its 8-stripe regression shows it is
  sensitive to load. Worth one A/B in the new area, not a priority.
- **#623** (Linux-only, untested on Windows): its write-watch journal (`watch/pages.rs`) and copy + digest parts
  touch the same paths as (a2) and (d1). It is too broad to stack with them; take its journal part on its own
  only after (d1) is measured.

## 4. Order and plan

1. **No code: measure the existing switches and PRs** (sessions already running for them: combo-501-614-318,
   threads-6-cores):
   `VICTORY_WIDE_THREADS=6`; #614 (or #318) + #126; #501. Each is one A/B with `python -I scripts/bench.py --last 2`.
2. **(a2) `VICTORY_REFRESH_AT_SUBMIT=1`**, phase 1 (read-only, watched, not carded copies), on top of what step 1
   kept.
3. (a2) phase 2: read-only copies in the card's memory, then measure how many spans are left.
4. #127 if the asking is still ≥ 3 ms.
5. (d5) card memory creation off the critical path, for the new-area spikes.
6. #36 and #60 only on a card with room left in its memory, or once textures show up on this thread.

### Plan for (a2): `VICTORY_REFRESH_AT_SUBMIT` (off by default)

1. **Switch:** `fn refresh_at_submit() -> bool` in the new `crates/victory-gpu/src/host/early_refresh.rs`, read
   with `crate::switch::on("VICTORY_REFRESH_AT_SUBMIT")`. Effective only with `VICTORY_ASYNC_SUBMIT`,
   `VICTORY_THIN` and `watch::light()`. Unset: nothing new is called.
2. **Hook:** in `queue/behind.rs:840` `submit`, after `thin::submitted(lists)`, call
   `early_refresh::post(recordings.clone(), seq)` (the `Arc<[Arc<Recording>]>`). `seq` is a number of its own, given here in line order (not `host::STARTED`, `host.rs:6075`, which counts host submissions after `VICTORY_JOIN_PARTS` joins them).
3. **One thread, `victory-refresh-ahead`,** takes posted submissions oldest first. For each one:
   - skip it if the behind thread has already taken it out of the line (a "taken" sequence the behind thread sets in `Lane::serve`, `queue/behind.rs:267`);
   - `Recording::wait()` (`list/thin.rs:219`), then `back()` → the host list;
   - under `deferred()` (`host.rs:7532`), collect `Step::Refresh` spans up to the first `Step::Copy`, `Step::Run`
     or `Step::Placed`, as `refresh_ahead` does (`host.rs:8953`); release the lock;
   - keep a copy only if it is `!written()`, `!carded()`, watched (1 or `GUARDED`), has no `pending` ranges and is
     not `nothing_new` already;
   - run `Shadow::update(from, len)` over them with `shadow::wide_each`. It is re-entrant: callers share the pool
     and each waits for its own jobs (`shadow.rs:1713`). Before each copy, take its new `refreshing: AtomicBool`
     with `swap(true)`; skip the copy if it was already set.
4. **On the submitting thread:** no change in phase 1. Its `nothing_new` answers yes for what was taken ahead.
   Optionally take each copy's `refreshing` flag around `Batch::update` (`host.rs:8842`) as well, so that two
   threads never copy the same copy at once.
5. **Counters** of its own (not `SPLIT` and not `PREPARING`, so the frame line stays comparable). One line per
   frame: "refreshed at the title's submit per frame (VICTORY_REFRESH_AT_SUBMIT=1): N submissions, C copies, MB,
   ms on helpers; skipped: begun already, written by shaders, in the card's memory, busy; S submissions reached too
   late".
6. **Tests** (`shadow::tests`):
   - a copy refreshed ahead, then title memory written, gets the new bytes at the submission's refresh;
   - a copy with a pending range is not refreshed ahead;
   - the walk stops at the first `Step::Copy`.
   Then `cargo test -p victory-gpu --lib shadow:: watch:: host::` and `cargo xtask policy`.
7. **Correctness in the title:** one run with `VICTORY_REFRESH_AT_SUBMIT=1 VICTORY_REFRESH_CHECK=1`.
   `refresh_check` (`shadow.rs:4232`) reports copies stale three refreshes in a row; expect none more than without
   the switch. Look for texture or geometry flicker in the new area.
8. **Measure:** the same save and the same walk (world, then the new area), `VICTORY_TEXTURE_POOL=0` in both runs,
   A = without the switch, B = with it, then `python -I scripts/bench.py --last 2`. Compare world fps, submitting
   thread ms, end. In the "preparing per frame" line, expect *refreshes* to fall and *known to copy nothing* to rise
   at equal draws. In the new line, check that "reached too late" stays small. Success: refreshes −5 ms or more in
   the world, with no new stale lines.

## Not covered by this study

- Nothing was run: the game was not launched and no build was made. The gains are estimates from one log.
- The split of the refreshes' own time (kernel read, journal, locks, waking threads) needs a `diagnostics` build
  (`copystat` `MoveUs`, `SLOW`); this log is from a release build.
- Whether the kernel's write watch marks pages written by our own `ReadProcessMemory` into title memory (copies at
  their place, when no asking stands) is assumed from `copy_mapped`'s use of `watch::writing`. Test it before
  phase 2.
- The host list's lifetime: the ahead thread reaches the host list through the recording while the behind thread may
  already be preparing, sending or even landing it. The "taken" check and the walk of `deferred()` must happen under
  one lock that the behind thread also takes before `send_late`, or the ahead pass must hold the list alive (the
  list is reset only after its flight lands). Settle this before writing step 3.
