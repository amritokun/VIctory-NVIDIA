# What was learned on the RX 7900 XTX (2026-11-23 to 2026-11-25)

One PC: i9-12900K (8 fast cores, 8 slow ones, 24 threads), 64 GB, Radeon RX 7900 XTX
24 GB, Windows 11, 1440p, Series X profile. Figures are of diagnostics builds with a
screenshot a second. Scenes are not the same from run to run, so read differences
under about 5 % as nothing. What a switch does is in the comment where it is read.

## Where a frame goes

Median of whole runs, same part of the prologue: 280 ms, then 124, 103, 75, now 46-65.
On the water (first boat mission) 46-53 ms.

The title needs 33 ms. Of a 55 ms frame on the water:

- **The thread that prepares submissions: 48 ms.** It is the wall. Steps of the lists
  18 (refreshes of host copies 10), steps done on the card 7, waiting for descriptor
  records 6, asking the write watch 5, copies in the card's memory 4, the title's bytes
  under shader writes 4.
- **The card: about 41 ms busy**, the next wall.
- **List calls: 36,000 a frame, 230 ms of work** spread over eight threads. In a street
  chase 67,000 calls and 430 ms.
- Descriptor records copied as plain bytes: 400,000 slots looked at, 40,000 mirrored a
  frame, most of them empty.
- Landing what shaders wrote: 16 MB a frame put as dwords, on a thread of its own.

## The one idea behind most of it

On the console the CPU and the graphics processor share memory. Here they do not, so
everything one writes and the other reads must be noticed and moved. Every large cost
is one of four: **noticing** writes of the title (write watch, guards), **noticing**
writes of shaders (hashes on the card, compares on the CPU), **moving** them, and
**waiting** until an order is safe. Gains came from making each of them narrower
(dwords, not pages), wider (threads, AVX2) or later (on the card, behind the frame),
in that order of size:

| What | Frame before | after |
|---|---|---|
| Descriptor records of draws' tables left to the draws | 280 ms | about 124 |
| Our hash passes over card copies, 64 threads a piece | card 79 ms | 66 |
| Preparing on a thread of its own, refreshes and records spread | 103 | 75 |
| List calls written down and translated by eight threads (`VICTORY_THIN`) | 75 | 68 |
| Submissions joined, card steps, textures sent ahead | 68 | about 63 |
| Title bytes under shader writes compared with AVX2 on six threads | 14 ms of it | 4-7 |
| Stores into guarded memory looked at first, fewer guards reset | 69 ms of threads' time | about 6 |

(Each figure is from the run in which it was measured; they overlap and do not add up.)

## Faults found, and what they were

- **Boats sank, the sea plane went under.** The ocean's height and displacement maps are
  textures that compute passes write and the title's physics sample on the CPU. They were
  never brought back to title memory. Fixed by Geckomacabre's read-back as merged in
  fxceless/victory-fork f5c03f3b; on by default here (`VICTORY_TEXTURE_BACK=0`: off).
  With it the boat stays up through a whole run; without it sank in every one.
- **A device loss about every 16 minutes**: a page fault inside a texture made in the same
  tenth of a second. A slot showed it before its upload had run.
  `VICTORY_SHOW_AFTER=1`; none in the sessions since (likely fixed, not proven).
- **A rare lost write** (6 of 200 runs of a stress test): a view was mapped between our
  look at its guards and our lock, and views were opened one after another. None in 603
  runs after.
- **Blocky patches**: indirect dispatches cut at 65,535 groups.
- **Square holes and dashed edges in shadows**: pixel shaders that read their quad's
  neighbours with wave reads; on AMD helper lanes take no part in them.
- **Cube reflections too blurred, wrong materials**: DXIL's `Log` is base 2, and
  normalized buffer codes were one step off.
- **Every ray missed**: the dispatch flag that says counts are threads, not groups.

## Measured and not worth it

- Unordered early pipelines for everything (AMD's compiler crashed).
- Series S profile, smaller textures, a second drawing queue, `ASYNC_SUBMIT` off.
- Mapping pages on sixteen threads: no more pages mapped, frames longer.
- Scalar buffer loads four dwords a call (`VICTORY_SHADER_OPT=127`): no gain on this card.
- Wave sizes, fused multiply-adds, fast reciprocals, raw picked buffers, leaving out
  barriers: nothing to 0.1 ms each. Exact RDNA float rules (`VICTORY_RDNA_FLOAT`): 0.8 ms.
- Running the console's shader code natively on the card: the Windows driver takes no raw
  code, the two generations differ, and a Vulkan host layer ends at the same compiler. What
  is left to gain from shader code was guessed at under 1 ms.
- An on-screen panel of numbers (`VICTORY_PANEL`): it helps finding where a frame goes but
  costs some, so it is off and F3 shows it.

## What is next

1. The preparing thread: split what one submission does over two threads in a row; ask
   for the next submission while this one is sent; view the card's own buffers where fills
   copy them now.
2. The card: small buffers' copies in its own memory (`VICTORY_CARD_BUFFERS_MIN_KB=64`,
   after fxceless c36971b2; not measured here yet), and the passes that run for nothing
   without rays.
3. Stalls: 270-660 s of a session were full of frames over 200 ms, almost all while new
   pipelines were made. `victory warm`, and a quarter of the workers for the slow ones.
4. Outdoor flicker: suspected to be one bad indirect record that uses up its list's
   budget, so that every later draw of it is empty. The log's frame line counts them;
   `VICTORY_INDIRECT_REST=0` is the experiment.
5. Memory, 40-46 GB private: lists' allocators 9 GB, windows 7, uploads 4
   (`VICTORY_MEMORY_MAP=1` lists it).

## The other repositories, compared

Read up to 2026-11-25: Marvisak/VIctory, fxceless/victory-fork, DexNom/VIctory,
Belobug/VIctory-Belobug-AMD, FQY55kai/ZJOU-VICTORY. What was taken is in the history,
each commit naming its source. In short:

- Marvisak's commits hardly apply any more; nearly all of what they fix is here, often
  another way. Taken: nearest normalized codes, d16 views, shader model flags.
- fxceless: the base. Newest taken: texture read-back, small buffers on the card, hashes
  over a buffer's own bytes.
- DexNom: thread counts of ray dispatches, cube gradients, joined sparse ranges.
- Belobug: pipeline workers for screen passes, the ambient stand-in's idea, pipeline and
  constant buffer bookkeeping (romainhedouin).
- ZJOU: render targets not set again; some shader corrections are being looked at.

# What was learned on an RTX 5070 Ti Laptop (2026-11-27 to 2026-11-28)

One PC: i9-14900HX, 32 GB, RTX 5070 Ti Laptop 12 GB, Windows 11 26100, Series X profile
(and Series S for the DLSS runs), release and diagnostics builds. Windows are aligned by
index and kept only where `draws/frame` agrees within 5 %, and medians are used, never
means — the same run's own fps average has read 7.76 where its median read 2.44.

## Where a frame goes here

Series X, in the world: **383-410 ms median**. Of it, `preparing` on the submitting thread
161-375 ms, the card 177-290 ms, copying back 57-85 ms, and the three overlap.

Inside `preparing`, the largest single item is a settle waiting for the card — **226-326 ms**
— and a microsecond breakdown by what was read (added while measuring this) shows it is
**all one thing: a fill of upload memory**. The blame line then names the blocker: a fill of
`0x20` bytes waits for shader writes declared over `0x11600000+0xae00000` — 174 MB. That
range is the view's own extent (`descriptor/host.rs` `buffer_copy`), not an over-wide guess,
so tightening it is not available; `VICTORY_ROOT_UAV_MB` only bounds the root path and
changes nothing here (310.5 / 334.5 / 341.8 ms at default / 4 MB / 1 MB).

`card_steps.rs` describes the same phenomenon from the AMD side (a 480-byte constant buffer
waiting on eleven skinning dispatches that write through one 174 MB heap view).
`VICTORY_FILL_TITLE=1` moves the wait — read-wait 310 -> 226 ms and preparing 236 -> 117 ms
— but the frame median stays at 404 ms: the buckets trade places.

## Five things that did not move this frame, and the numbers

Each of these shortens work the frame does not wait on here. Reporting them so the next
person does not spend the days again:

| What was tried | What it changed | Frame |
|---|---|---|
| Leaving both shadow masks out | GPU -44 ms, fps 5.02 -> 6.46 | interiors and hair go dark, so not a fix |
| Halving the non-hair mask's dispatch | nothing measurable | the switch was not reaching that pass (indirect), retracted |
| Another branch's pipeline group (`-Fast`) | GPU -21 % (389 -> 308 ms) | 2.40 -> 2.40 fps |
| Striping the mapping lock, 4 stripes | GPU -24 %, and submit lock wait 202 -> 23 ms | 2.44 -> 2.36 fps; the win is only in **loading** frames: 499 -> 258 ms |
| DLSS Super Resolution, once the files were complete | 1.00 upscalings a frame, 375 done, none failed | 400 ms against 399 without it |
| The title's own upscaler set lower (`fsrQuality` 2 -> 4) | internal resolution clearly lower | 406 ms against 400 |

The last two make the point best: **lowering what the card renders changes nothing**, so
this frame is not limited by pixel work, and the `on the GPU` figure is not pure execution
time either — it moves with the queue.

## Faults found

- **No DLSS at all, for days, without a word.** `victory.exe upscaler-check` said
  "DLSS NOT supported ... feature missing" against a Streamline folder that had
  `sl.dlss_g.dll` but no `sl.dlss.dll` or `nvngx_dlss.dll`. `victory.exe get-dlss` fixed it
  and the same check then said "DLSS supported, frame generation supported". Worth having
  the check say which file is missing, not just which feature.
- **A MiB count that wrapped.** `VICTORY_UPLOAD_QUEUE` parsed a MiB count with
  `mebibytes << 20`, so a large enough setting became a small gate. `checked_mul` now, with a
  test, found by ANDREANIADS reading the pull request.
- **A pad that was never there.** The title's XInput slot asked the system `XInputGetState`,
  which answers 1167 on all four slots for a GameInput synthetic pad; loading
  `Microsoft GameInput\x64\XInput1_3.dll` first makes the pad appear.

## The one lever left

Since neither GPU work nor internal resolution moves the frame, what is left is the
submission pipeline itself: every submission is prepared, sent, waited for and copied back
before the next is looked at (`VICTORY_LATE_WAIT` off by default, and its two stages moved
preparing 105 -> 69 ms while the frame stayed put). Two frames in flight end to end —
`settle`, the relay that lands flights, `copied_read`, the queue behind — is the next thing
worth measuring, and the only one of these that can plausibly reach 15 fps at Series X.

# What was learned on an RTX 5080 (2026-11-27)

One PC: Ryzen 9 9950X3D (16 cores, 32 threads), 64 GB, RTX 5080 16 GB (driver 621.24),
Windows 11 26300, NVMe SSD. Series X profile, 2560x1440 output, DLSS Performance, frame
generation off, diagnostics build at `df2daaf`, pipelines made ahead with `victory warm`.
Two runs over the same stretch of the title, from the same save: the cutscenes of Lucia's
arrest, the café and the prison interview, then Jason's introduction on the boat and a
minute standing still on it. Run A with the launcher's settings, run B the same plus
`VICTORY_BVH_BUILDER=1` (and `VICTORY_BVH_TRACE=1`). Figures are the log's ten-second lines;
"steady" is the last 70 s of each run, on the boat, where `draws/frame` agrees within 5 %.

## Without the builder: the card waits for us

| Run A | Median of the run | Steady (boat) |
|---|---|---|
| Frames a second | 35.2 (p10 26.1, p90 45.2) | 34-38 |
| Frame | 28.4 ms | 26-29 ms |
| `preparing` | 21.1 ms | 20-22 ms |
| The card busy, by its own clock | 71 % | 68-87 % |
| Draws dropped without a host pipeline | 127 a frame | 80-90 |

The card is idle 8-9 ms of a frame, and the log names that time as "while the submitting
thread was working (the card idle behind us)". On this card the frame is the submitting
thread's, as on the 7900 XTX.

## With the builder: the cost is on the CPU here, not on the card

| Steady, on the boat | A | B (`VICTORY_BVH_BUILDER=1`) |
|---|---|---|
| Frames a second | ~35 | ~23.5 |
| Frame | ~28 ms | ~42 ms |
| `preparing` | 20.5 ms | 31 ms |
| The submitting thread worked | 26.5 ms | 44.4 ms |
| The card busy | 68-87 % | 62-84 % |
| The card idle behind us | ~8 ms | 8-15 ms |
| Copies (frame line) | 10.0 ms, 37 MB | 15.1 ms, 41 MB |
| Copying back (relay) | 5.2 ms | 9.1 ms |
| Landing: merging what was fetched | 1.6 ms | 4.9 ms |
| Landing threads waiting for the title's bytes going in | 1.1 ms | 9.5 ms |
| Draws dropped without a host pipeline | 80-90 a frame | 1 |

On the 7900 XTX the builder cost some 40 ms of the card a frame (`fork-ray-tracing.md`).
On the RTX 5080 the card keeps its headroom and is still idle behind the submitting thread;
what grows is our side of title memory by address (23,810 pages, 1.5 GB in 25 arenas, about
24 pages a frame touched with no copy): copies, copying back and landing. So here 30 fps
with the title's ray tracing is the same problem as 30 fps without it, the submitting
thread, plus about 10 ms of landing and copies.

The 127 draws a frame dropped in run A are 1 in run B: they are passes that need the
builder's pipelines.

## The first minutes with the builder

Run B was made twice; the second time after a `victory warm` that found nothing left to
make (88,605 pipelines known, all made before). Both times the first three minutes of the
cutscenes ran at 1-4 frames a second (frames of 270-930 ms), and both times the boat settled
at the same figures (second run: 21-25 fps, 39-47 ms, `preparing` 27-31 ms). So the slow
start is not pipelines missing from the driver's cache. What the log shows in it:

- The builder unpacking the shipped static structures: 700-1,040 builder dispatches a
  frame, 30-75 MB of packed structures arriving every ten seconds, 500-1,050 pages a frame
  touched that had no copy yet. After about two minutes it falls to 180-280 dispatches.
- Pipelines still being made: about 1,100 in flight at the start, drained after 3.5 min
  (run A, same build and book: about 830, drained in one minute).
- The card 6-20 % busy and, of a 270 ms frame, about 190 ms "while the title had not
  submitted": the title itself is not giving us work then. What it waits for is not shown
  by these lines.

Cutscene audio ran on meanwhile while the picture stood still for seconds (for less time in
the second run). The picture, both times: blown-out light and black patches, more broken
than without the builder; milder in the second run.
## The structures' sizes

Of the copies of dynamic structures `VICTORY_BVH_TRACE` recorded, 175 of 2,972 (first run)
and 63 of 2,967 (second) were of a structure whose compacted size it had seen arrive; it saw
each size arrive one frame after it was asked (`0x0 -> 0x21300`). Whether the other copies
used a stale size, or the trace does not tie them to their ask, is not settled by these runs.

## Shaders on 32-lane waves

`victory shaders` with `VICTORY_HOST_WAVE=32`: 25,760 in the cache, 225 do not translate:
198 containers without a vertex, pixel, compute or mesh program, 22 wave64 programs with no
wave32 lowering, 5 with a descriptor read only as data. Two of the 22 were created in these
runs (`6b82bc7d22016cb5`, `a10179ab7eda0dc3`, both compute).

# What was learned on an RTX 5060 Ti (2026-11-28)

One PC: Ryzen 7 7700X (8 cores, 16 threads, 32 MB L3), 32 GB DDR5-5600, RTX 5060 Ti 16 GB
(PCIe 4.0 x8, driver 617.42), Windows 11 26300; the repository on a hard disk. Series X,
1440p output, DLSS Quality, the launcher's settings. Figures are medians of the per-second
`frame times` lines over 150 s, standing at the save point after a load (about 3,800-4,100
draws a frame); the same save every run, so runs can be compared.

## Where a frame goes here

Release build, as the launcher had it: **38.9 ms (25.7 fps)**. The submitting thread is busy
38 ms of it; the card is 87 % busy by its own clock and idle 8-12 ms a frame behind that
thread. `nvidia-smi` says 98-100 % "utilization" at 85-95 W of the card's 180: it is busy with
little work at a time, not full.

**Lowering what the card renders changes nothing**, as on the 5070 Ti Laptop: DLSS Balanced
38.2 ms and Performance 37.6 ms against Quality's 37.8 (the card's busy share falls from 87 to
79 %, its power from 93 to 81 W). The frame is the submitting thread's.

Memory: the process holds 20 GB of the 32 (23 GB private), the system has about 1 GB free and
pages in now and then (up to 23,000 pages a second in one sample). Of the resident 21.6 GB the
title's own heaps and views are about 10 GB; ours about 10 (process heap 2.9, windows 2.6,
write-combined buffers 1.5, other private 2.9). The card holds 9.5-10.8 GB of 16.

## The title's threads on a PC's processors

The title sets its threads' processor masks for the console's seven cores, and Windows takes
them as they are (`SetThreadAffinityMask` is not ours): eight workers at `HIGHEST` on
processors 0-7 (four cores), ten threads on 8-12, one at `TIME_CRITICAL` on processor 13 alone,
the main thread on 0-13. Our threads may run anywhere and run at normal or above-normal
priority, below the title's workers; the last core (14-15) is ours alone. The submitting
thread ends up there, beside threads that translate lists.

## The submitting thread, from a profile

`VICTORY_PROFILE` (40 s, 10 ms, the diagnostics build; frames named with the PDB through
DbgHelp): of the submitting thread's samples, 22 % wait for the threads a refresh is spread
over, which themselves spend more than half of their working time waiting for the guards'
lock (`watch::guards`, taken by `watch::writes` for every copy brought up to date, with
`VirtualProtect` under it); 15 % ask which pages were written (`GetWriteWatch`, the guards);
10 % `merge_under_writes`; 9 % the card's steps; about 12 % the heap (allocations); 8 % the
frame recorder (diagnostics only). The threads that translate lists are half idle; of their
work 83 % is `State::bind` (draws' descriptor tables, `make_listed`).

## The card's frame, from a capture

`VICTORY_RECORD` with the trigger file; replay with the game closed. The title's own watchdog
(image +0x2215A60: a thread that wakes each second and writes address 0 after 30 seconds
without the title's heartbeat) ended the first two captures, which stand the title still for
longer than that here; writing 1 to its "disabled" byte (+0x71B6330) before the capture let
the third finish (2 min 14 s). `VICTORY_NO_WATCHDOG`, which `play-gta.ps1` sets, is read
nowhere in this tree.

The frame on the card: **34.1 ms**; without our hash and compare passes (`--skip-hash-passes`)
**27.2 ms**. Of their 6.9 ms nearly all is one thing: **15 submissions a frame end with a
compare of the whole 174 MB heap** (2,752 pieces of 64 KiB each, at about 380 GB/s: the
card's bandwidth). Each is a batch of skinning dispatches that writes through a view of the
whole heap (`card_steps.rs` describes them), so the whole heap is declared written. The
batches are not joined into one flight because each next one begins with a 480-byte copy out
of the heap (a constant buffer, done on the card), which `joinable` refuses. The same declared
range is why the title's ring of constants, in that heap, goes through `merge_under_writes` at
every submission. Narrowing those writes, or comparing once for several flights, is the
largest single gain left on both sides; neither is done here (when a flight's writes reach
title memory against the fences the title is told of is what keeps geometry whole).

The other 528 passes are small (1 to 20 pieces). A form of the compare that asks for 32 of
each thread's 16-byte pieces at once and reads the 64 hashes nine at a time (the same hash,
`torn::hash`; the WARP test compares them) took the frame from 34.7 to 33.6 ms in the replay
(`--shaders-b`), and is the shader now.

## Switches measured here

The title saves itself while it stands there (`SARC0015`, its automatic save, a new version
during most runs), so each run loads a later hour of the day than the one before: from the
eighth run on the save point showed 4,400-4,850 draws a frame and ran faster, where the first
seven had 3,800-4,100. Only runs next to each other compare; `VICTORY_AB` in one run is the
better measure.

| What (release, median of 150 s) | Frame | Next to |
|---|---|---|
| As the launcher had it | 38.9 ms | |
| The new compare and `VICTORY_FAULT_UNLOCKED=1` | 37.8, again 37.5 | 38.9 |
| and `VICTORY_SUBMIT_CORE=1` (the submitting thread on a core of its own) | 37.9 (more draws) | 37.8 |
| and `VICTORY_WIDE_THREADS=3` (in place of 6) | 38.0 | 37.8 |
| and DLSS Balanced / Performance | 38.2 / 37.6 | 37.5 |
| and `VICTORY_WIDE_REFRESH=0` (which also turns off refreshing ahead and `JOIN_PARTS`) | 36.7; with `HELPER_PRIORITY=2` 38.2 | 35.0, 35.6 |
| and `VICTORY_HELPER_PRIORITY=2` (`HIGHEST` for the submitting, translating and waited-for threads) | 34.8, again 35.6 | 35.0 |
| `VICTORY_CARD_BUFFERS_MB=4096` | nothing: every title buffer of 64 KiB to 1 GiB was on the card at 2,048 already (2,183 MB), none was turned down | |

In one diagnostics run with `VICTORY_AB` (four cycles of 30 s phases): none 39.4 ms, the own
core 38.1, unlocked faults 38.4, both 37.5; refreshes 13 -> 11 ms with unlocked faults. A
second, noisier run did not repeat the own core's gain, and a third (five cycles, unlocked
faults on throughout) settled it: none 34.8 ms, the own core 35.2, `VICTORY_GUARD_HOT=50`
38.5 (the blocks it leaves open are copied whole at every refresh: copies to the card 6.6 ->
9.2 ms), both 38.4. The launcher now sets `VICTORY_FAULT_UNLOCKED=1`; the own core stays a
switch, off.

## Walking through the city

Standing still says little of play. With the player walking through the city (5,400-8,800
draws a frame, a different stretch each run, so read the rows as a range), release builds,
150 s each; rendered frames are the title's, shown ones what DLSS Frame Generation presented:

| Run | Rendered fps: mean (seconds' least - most) | Shown fps | Longest frame | Draws |
|---|---|---|---|---|
| Series X (first) | 16.0 (0.6 - 23.1) | | 1.7 s | 7,463 |
| Frame generation 2x | 12.6 (5.4 - 19.3) | 25.1 | 0.5 s | 8,823 |
| Frame generation 3x | 12.8 (3.5 - 16.7) | 38.4 | 1.5 s | 7,032 |
| Series S | 19.0 (6.7 - 28.5) | | 1.3 s | 7,202 |
| Series S, frame generation 2x | 18.3 (5.8 - 23.4) | 36.5 | 0.7 s | 6,971 |
| Series X (last) | 18.2 (1.0 - 28.0) | | 1.7 s | 5,409 |

Moving, the card waits on us less and we on it more: `on the GPU` 10-41 ms a frame at 7,000-
10,600 draws, the submitting thread 35-44 ms, copies 60-90 MB and textures 30-50 MB a frame.
On Series X frame generation costs a fifth of the rendered rate; on Series S almost nothing
(its output is 1920x1080, these monitors' own size, where Series X makes 2560x1440).

The stops of a second or more are memory, not pipelines (none were being made): in one run
45,000 waits for new memory to be resident (`MakeResident`, `VICTORY_WAIT_RESIDENT`) took
27.7 s, the longest 1.6 s, with the texture queue at 94.9 % of a 15 GB budget and the PC
with about 1 GB of its 32 free. The wait is what keeps the device from faulting on textures
not mapped yet (2026-11-25), so it stays; less memory in use is what would shorten it
(Series S with frame generation held 11.5 GB of the card against 13-15).

This PC's `victory-settings.txt` (the F1 menu's file) now asks for Series S with frame
generation 2x.

## The heap's declared writes narrowed (`VICTORY_WIDE_PIECES`)

`crate::wide`: a declared range of 32 MiB or more of a copy in the card's memory is declared whole
for the copy's first 64 frames, the pieces the compares find changed are noted, and from then on
only those are declared; 32 MiB of the range a frame are compared in turn without being declared,
and a piece found changed there is declared from then on. In the city: 1,914 MB a frame asked,
82-234 MB declared, 282-315 pieces of 64 KiB found written in all (none new after the first
minutes).

Diagnostics A/B (30 s phases, Series S + FG 2x, the player moving through the city, 5,400-12,500
draws a frame): at about 6,000 draws the submitting thread 36.0 -> 34.4 ms a frame (planning the
card's steps 3.7 -> 1.1, the title's bytes under flights' writes 2.1 -> 1.1; but refreshes +1.1
and copies to the card +9 MB: the title's ring of constants, no longer under declared writes, goes
up by written 4 KiB parts where `merge_under_writes` sent the dwords that changed); at 10,000-12,500
draws the frame 83.4 -> 76.0 ms (the card's compares were most of the difference: "on the GPU" 21
-> 14 ms). Screenshots of both sides alike. On in the launcher.

## Guarding a submission's view memory ahead (`VICTORY_GUARD_AHEAD`, off)

In the heaviest stretches of that run the threads waited 77-121 ms a frame for the guards' lock
(some 500 view ranges a frame guarded one at a time, 1,600 blocks made read-only). With the switch
the submitting thread guards the submission's view ranges once, joined, ahead of its refreshes,
and the journal answers for them (as `ask_once` does for write-watched memory). Diagnostics A/B at
the save point (4,600-5,500 draws, 9 phases a side): waits for the guards' lock 17.2 -> 2.2 ms a
frame, refreshes 11.2 -> 8.4, copies 14.4 -> 11.4; but the guarding is now on the submitting thread
alone (+2.7 ms in its asking), so that thread is as long as before (36.2 ms) and so is the frame.
Off until it is measured where the lock was the trouble (the city at 10,000 draws and more).

Of that guarding, 57 % went to making the other views of the pages read-only (`cover`), a call a
block; joining those into runs found almost nothing to join (0-2 runs a frame): the views that need
it are blocks apart.

What `VirtualProtect` costs here (64 KiB blocks of one view, a test program): 1 microsecond alone,
1.2 with 14 other threads of the process running, but 4.3 with two threads changing protections at
once and 30 with seven (fewer calls a second in all than one thread makes). Calls are dear when
other memory calls of the process run beside them (the title's faults, which change protections
too, its mappings): fewer calls help, more threads making them do not. In a timeline the title's
own faults took about 1 ms a `VirtualProtect`.

## Where the frame waits

At the save point (4,700 draws) the submitting thread works 36 ms of a 47 ms frame, and a few
milliseconds less of its work do not shorten the frame. The timeline's chain (`VICTORY_TIMELINE`)
runs mostly through two of the title's threads, "outside our spans". The title keeps at most two
frames in flight: before it begins one it waits for the frame before the last to be done on the
card (image +0x2474740 calls +0x4fb0a50, a loop of `monitorx`/`mwaitx` on the fence's value and
`Sleep(0)`: 21 % of its main thread's time in a profile, 1,308 sleeps in six frames), and the
render thread waits for its five "Subrender" threads (+0x23cf4c0, 40 %). The fence it waits for
is written when the relay has landed that frame: the frame is the whole chain (the submitting
thread, the card, the landing), not the submitting thread alone. One frame of that chain went
through "landing: read-backs, telling the title" for 18 ms.

## Reflex's sleep in our present (`VICTORY_REFLEX_ASIDE`)

With DLSS Frame Generation the present call is Streamline's, made on the line's thread
(`crate::queue::behind`), the thread every submission is prepared on. In the release logs that call
took 6-11 ms a frame, and a profile of that thread had it in the driver, in a loop of `SleepEx` and
`QueryPerformanceCounter` under `sl.dlss_g`: Reflex's low-latency sleep, which the driver makes in
the present when the app calls no `slReflexSleep` (Streamline's guide asks for one every frame; we
called none). Calling `slReflexSleep` on that thread after the present moved the same sleep there
(5.7 ms a frame, the present 0.1 ms). It holds back the thread the frame waits for, while the
title's frames begin on the title's own threads, which Reflex does not pace: it costs frames and
buys no latency here.

What was tried (diagnostics A/B, 30 s phases, standing at the save point, 6,700-6,900 draws):

| What | Median frame (mean) | Note |
|---|---|---|
| Reflex low latency off (`VICTORY_REFLEX_MODE=0`) | 43.5 -> 40.0 ms (46.1 -> 43.2) | Streamline logs at every present that Reflex must be on and active; frame generation's status 0x2 |
| The present call on a thread of its own, Reflex on | 44.5 -> 44.1 ms (47.7 -> 46.1) | Reflex's sleep there grew to about 22 ms a frame: each frame shown that much later. Dropped |
| `slReflexSleep` on a thread of its own (`VICTORY_REFLEX_ASIDE=1`) | **46.8 -> 42.2 ms (48.2 -> 44.0)** | the present 6.6 -> 0.1 ms; no errors; that thread sleeps 4-22 ms a frame, nothing waits for it |
| The render-submit markers where our thread begins sending (release, apart) | 22.3 -> 21.7 fps | no gain. Dropped |

Borderless full screen changed nothing of it (the sleep 4.2 ms a frame against 5.6 windowed).

Moving through the city (diagnostics, `VICTORY_AB=30,VICTORY_REFLEX_ASIDE,VICTORY_GUARD_AHEAD`, the user
playing 22 minutes, 44 phases in the world at 3,800-8,400 draws), each phase against the nearest ones
with only that switch off: **`VICTORY_REFLEX_ASIDE` -20.9 ms a frame** (58.6 ms at 6,282 draws against
86.4 at 6,562). Without it the phases' median frame sat at 71.4 ms (14 fps) whatever the draws, phase
after phase: Reflex's sleep in the present held the frame there, on a 60 Hz screen. `VICTORY_GUARD_AHEAD`
+0.9 ms: no gain moving either, it stays off.

With the sleep gone the card is what the frame waits for. Its own timestamps (`VICTORY_CARD_SPANS=1`)
say it works 37-38 ms of a 42-44 ms frame on our submissions and stands idle 5-8 ms between them. A
frame captured there and replayed (`victory replay --timing detailed`): **41.7 ms on the card**, of
which ours about 1.5 ms (argument clamps 0.67, compares 0.46, copies); the title's own work the rest:
draws 11.2 ms, mesh draws 9.2, dispatches 8.5, indirect dispatches 7.1, indirect draws 1.2, copies of
textures 1.0; one compute pass (`1f1fbd86759b3da2`) takes 2.5 ms in a single dispatch, one mesh
pipeline (`f0c7efd2aceb2aaa` / `7d85c9cab3c80721`) 4.1 ms in 348 draws.

The processor is as full: in a diagnostics run the process used 633 ms of user and 134 ms of kernel
time a frame on its threads (the 7700X has 16), and the lists the title records took our
translating threads 186 ms a frame in release (370 in diagnostics), most of it `State::bind`.
# What was learned on an RTX 5090 D (2026-11-28)

One PC: Ryzen 7 9800X3D (8 cores, 16 threads), 48 GB, RTX 5090 D 32 GB (driver 621.14),
Windows 11 28000, NVMe SSD. Series X profile, 3840x2160 output, DLSS Balanced (Preset K),
DLSS Frame Generation 4x (Streamline 2.14.16, NGX 310.9.16), release build at `a4d05e7`,
25,758 shaders translated ahead (`victory shaders`) and 4,010 used pipelines warmed ahead
(`victory warm --used`) on one shared `victory.exe` path so every run hits the same driver
cache.

Three runs over the same outdoor stretch from the Jason's House post-first-mission save
(discussion #573), restored from an identical snapshot before each start and driven by the
same 120 s `VICTORY_KEYS_FILE` camera and walk sequence. Run A is unmodified `a4d05e7`;
run B adds #666 (splitting `VIEW_SHAPES` out of `VIEWS`, 64-bit `FxHasher` maps and a
read-check in `forget`); run C combines #548 (gating the `Counting` global allocator on
`diagnostics`) with #542 (`VICTORY_CARD_AWAKE=0`). All 51 `VICTORY_*` switches are identical
across A and B; only `VICTORY_CARD_AWAKE` differs in C.

Run A ran first while `host-pipelines.bin` grew from 17 KB to 35.5 MB; runs B and C loaded
the saved 35.5-36.0 MB library at start. To keep first-run library saves out of the frame
comparison, "clean" figures below skip the first 25 s and exclude every five-second line
within 10 s of a library save or with GPU wait >= 1.0 ms (0 pipeline waits >= 50 ms in all
three runs).

## At 4K on a 32 GB card, the submitting thread and locks hold the frame

In this 7,500-10,000 `draws/frame` outdoor stretch at 3840x2160, the card wait reported on
the frame line stays at 0.0-0.2 ms in clean windows (`preparing` 35.9-38.9 ms, `copying
back` 6.9-8.9 ms). In the warm tail (last 100 s of each run), the submitting thread averages
47.6 ms a frame in A, 46.5 ms in B, and 42.8 ms in C:

| Submitting thread work (warm tail, per frame) | Run B (`a4d05e7` + #666) | Run C (`a4d05e7` + #548 + #542) |
|---|---|---|
| Total in submissions | 46.5 ms | 42.8 ms |
| Lists' steps (refreshes inside it) | 24.6 ms (16.7 ms) | 23.0 ms (15.0 ms) |
| Planning steps done on the card | 7.8 ms | 6.7 ms |
| Copies in the card's memory | 7.0 ms | 6.5 ms |
| Asking the write watch | 4.7 ms | 4.2 ms |
| Putting the title's bytes under flights' writes | 3.4 ms | 2.5 ms |
| Sending the lists | 1.5 ms | 1.3 ms |

Roughly 85-88 % of the refresh flushes (6,100-8,400 of 7,150-9,600 per frame) are logged as
"known to copy nothing".

## What moved the outdoor frame (#666 and #548 + #542)

| Clean metric (no library save within 10 s, GPU < 1.0 ms) | A (`a4d05e7`) | B (+ #666) | C (+ #548, #542) |
|---|---|---|---|
| All clean ticks (avg 7,513 / 7,517 / 7,651 draws) | 20.15 fps / 51.1 ms (med 18.60) | 21.78 fps / 47.7 ms (med 19.70) | 22.07 fps / 46.8 ms (med 21.45) |
| Heavy `draws >= 9,000` (avg 9,642 / 9,542 / 9,539) | 18.16 fps / 55.3 ms (max 62.6) | 19.06 fps / 52.5 ms (max 57.4) | 18.93 fps / 53.1 ms (max 57.8) |
| Medium-heavy `7,000-8,999` draws | 17.60 fps / 56.9 ms | 18.77 fps / 53.4 ms | 21.39 fps / 46.8 ms |
| `the views' lock` wait (warm last 100 s) | 38.3 ms / 5 s (max 96) | 18.4 ms / 5 s (max 83) | 29.9 ms / 5 s (max 92) |
| DLSS FG 4x output (warm run average) | 72.3 fps | 80.4 fps | 86.7 fps |

The two changes hit different bottlenecks. In B, splitting `VIEW_SHAPES` and switching
`VIEWS` maps from `BTreeMap` to 64-bit `FxHasher` halves `the views' lock` wait (-52 % in the
warm tail, -51 % over the full run) and gives the largest drop in the heaviest `9,000+`
bucket (-2.8 ms). In C, removing the unconditional `Counting` global allocator from release
builds (#548, paired with `VICTORY_CARD_AWAKE=0`) cuts submitting-thread work by 4.8 ms a
frame (-10.1 %) while leaving `the views' lock` at 29.9 ms / 5 s — confirming the lock
reduction in B is independent of library warmth and that B and C are complementary.

## The biggest lock left: the texture queue

In the same outdoor runs, `the texture queue's lock` (`TextureQueue` in
`crates/victory-gpu/src/descriptor/host.rs`) dwarfs `the views' lock` by 6-10x:

- Warm tail average wait: **226.4 ms / 5 s** in run B (73.0 ms pass + 153.4 ms other
  threads, peak **666 ms**) and **277.6 ms / 5 s** in run C (75.3 ms pass + 202.3 ms other
  threads, peak **593 ms**).
- In busy five-second windows, the lock is taken **34,000-78,591 times** (up to 63,666
  `noting a slot's record` calls even with `QueueMarks` skipping ~2.0 million no-op calls).
- Most of the wait (up to 286 ms of 365 ms in a single 5 s window) is recording threads
  piling up behind `due_and_census`, which holds the `Mutex` for **51-70 ms / 5 s** (~200
  calls) scanning `BTreeMap<u32, Waiting>`. Replacing `BTreeMap` with a contiguous dense
  array and `O(1)` index (and separating the cold 40-byte `Checked` tuple from the hot scan
  fields) is an uncontested next target.

## Shaders on 32-lane waves (`a4d05e7`)

`victory shaders` with `VICTORY_EARLY_DEPTH=1` on RTX 5090 D (`Wave32`): 25,758 in the
cache, 227 do not translate (198 non-graphics/compute containers, 24 wave64 programs with no
wave32 lowering, 5 with a descriptor read only as data), finished in 155 s on the 9800X3D.
`victory warm --used --jobs 8` compiled 4,010 used pipelines in 567 s (0 crashes, 6 without
a host pipeline; median 202 ms, p90 2,977 ms, p99 10,764 ms, max 19,421 ms).

# Clipping GPU-read-only sub-ranges from shader UAV writes (2026-11-28)

## Cause of the 174 MB heap read-after-write waits

On the console, a title can reserve one virtual placeholder (`MEM_RESERVE_PLACEHOLDER`),
split it with `VirtualFree(..., MEM_PRESERVE_PLACEHOLDER)`, replace each sub-range with
`XMemVirtualAlloc(..., MEM_REPLACE_PLACEHOLDER, protect)` carrying distinct Xbox GDK
`PAGE_GRAPHICS_*` protection bits, and then place a single large buffer and raw UAV across
adjacent regions of mixed GPU protection.

In particular, the 174 MiB (`0xae00000`) heap noted above spans a 27 MiB (`0x1b00000`)
prefix allocated with `PAGE_GRAPHICS_EXECUTE_READ` (a CPU-written constant/upload ring)
followed by 147 MiB (`0x9300000`) allocated with `PAGE_GRAPHICS_READWRITE`. Previously,
`XMemVirtualAlloc` returned early on `MEM_REPLACE_PLACEHOLDER` without recording GPU
protection bits, so binding a raw UAV over all 174 MiB declared the read-only 27 MiB prefix
as shader-writable. Every CPU upload-buffer fill reading from that prefix then either
stalled waiting for in-flight submissions or was diverted into `card_steps` (~4,000-7,500
fills/frame).

Tracking `PAGE_GRAPHICS_READONLY`, `PAGE_GRAPHICS_EXECUTE`, and
`PAGE_GRAPHICS_EXECUTE_READ` (without `PAGE_GRAPHICS_READWRITE` /
`PAGE_GRAPHICS_EXECUTE_READWRITE`, and excluding `PAGE_GRAPHICS_NOACCESS`, which is passed
on empty placeholder reservations) in `xmem.rs` and subtracting those intervals in
`Shadow::shader_writes` (`VICTORY_GPU_RO_SKIP`, on by default; `VICTORY_GPU_RO_SKIP=0`
disables) clips only the 27 MiB read-only prefix while leaving the 147 MiB writable suffix
and explicit `CopyBufferRegion` destinations (`Shadow::gpu_writes`) untouched.

## Verification and RTX 3080 A/B measurements

One PC: Windows 11, NVIDIA GeForce RTX 3080 10 GB (driver 621.14), Series X profile,
2560x1440 output, release build, warm shader/pipeline cache (`0` pipelines compiling),
frame generation off, identical scripted startup/cutscene/world sequence (115-120 s per
run).

- **Verification (`VICTORY_GPU_RO_CHECK=1`, diagnostics build):** leaves full UAV ranges
  declared and checks every flagged 64 KiB piece in `CardPlan::check_gpu_ro` against
  recorded GPU-read-only ranges. **0 warnings** across boot, menu, cutscene, and gameplay
  (~320 compare passes/frame).

### DLSS Performance (2560x1440 output, 1280x720 internal — CPU/submission-bound)

| Metric (3D world & cutscene) | `VICTORY_GPU_RO_SKIP=0` | `VICTORY_GPU_RO_SKIP=1` | Change |
|---|---:|---:|---:|
| Median FPS | 20.80 | 24.15 | +16.1 % |
| Median frame time | 48.00 ms | 41.45 ms | -6.55 ms |
| Steady gameplay (~5,050 draws/frame) | 21.7 fps (46.0 ms) | 24.6-25.2 fps (39.8-40.6 ms) | +15-16 % |
| Total DLSS frames rendered (115 s) | 1,547 | 1,828 | +18.2 % |
| Submit-thread `preparing` (median / late) | 44.30 / 49.0 ms | 40.00 / 35.5 ms | -4.3 to -13.5 ms |
| `waiting for flights` (median / gameplay) | 2.90 / 8.6 ms | 0.90 / 0.4-0.6 ms | -69 % to -94 % |
| `planning card_steps` (median) | 3.10 ms | 1.60 ms | -48.4 % |
| `card_steps` fills/frame (median) | 3,986 | 1,023 | -74.3 % |
| `merge_under_writes` (median) | 2.30 ms | 1.50 ms | -34.8 % |
| Card upload ranges/frame (median) | 16,383 | 4,855 | -70.4 % |
| Card pieces compared/frame (median) | 6,421 | 5,555 | -13.5 % |
| GPU-read-only UAV bytes clipped (median) | 0.0 MB/frame | 206.4 MB/frame | — |

### Native 2560x1440 (`--dlss off` — heavily GPU-bound in 5,000-draw scenes)

| Metric (3D world & cutscene) | `VICTORY_GPU_RO_SKIP=0` | `VICTORY_GPU_RO_SKIP=1` | Change |
|---|---:|---:|---:|
| Median FPS | 13.70 | 14.50 | +5.8 % |
| Submit-thread `preparing` (median) | 75.60 ms | 65.00 ms | -10.60 ms (-14.0 %) |
| `waiting for flights` (median) | 35.70 ms | 20.50 ms | -15.20 ms (-42.6 %) |
| `planning card_steps` (median) | 4.50 ms | 2.40 ms | -46.7 % |
| `card_steps` fills/frame (median) | 6,499 | 1,510 | -76.8 % |
| Card upload ranges/frame (median) | 3,462 | 656 | -81.0 % |

- **Window and taskbar icon** (`VICTORY_ICON`; on by default, `0`: off). At the first top-level
  window a worker thread reads the logo files the user's own `MicrosoftGame.config` names in
  `ShellVisuals`, scales them with WIC to the DPI-correct big and small icon sizes and posts
  `WM_SETICON`. `VICTORY_ICON=<file.ico|file.png>` uses that file instead. Nothing of the
  title is stored in the repository. Not yet checked in a run (title bar, Alt+Tab, taskbar).

- **Title bar follows the system theme** (`VICTORY_DARK_TITLE`: unset/`auto` follows the apps
  setting, `1` always dark, `0` off). Sets `DWMWA_USE_IMMERSIVE_DARK_MODE` at the first top-level
  window and again on a live theme switch. Not yet checked in a run.

## Warm once per translator (VICTORY_WARM_SHARED=1, off by default)

Every new worktree re-warmed ~4,250 used pipelines (about 6.5 min) because the warm mark hashed the running victory.exe path. With VICTORY_WARM_SHARED=1, `warm --used` also stores what it makes in host-pipelines.bin, marks each pipeline done only after a save that holds it, and the mark leaves the program path out (translator, driver, samplers, card only). A second worktree on the same cache folder with the same translator then finds every mark and the library and makes nothing. Not measured yet.

## After the merge with main of 2026-11-29: the send spares let go every second

The merged build (main 829188e9) stood at 14.8-17.1 fps at the save point where the branch had 22.3,
the submitting thread 51-55 ms a frame against 36. A profile of that thread: 9.9 % of its samples in
`ID3D12Resource::Map` of new send memory (`send::take` -> `upload_buffer_own`) and 7.2 % releasing it
(`sweep` -> `send::trim`). The sweep, once a second, lets the spares of every pool go under host memory
pressure (`residency::pressured`: under 3 GiB of RAM free), and with the title at 20 GB of a 32 GB PC the
pressure never ends: the send memory every frame takes was released and made again each second. Now
`send::trim` lets go only the spares no submission gave back since the sweep before (all of them when
commit is critical, as before): 19.6 and 20.7 fps in two release runs (6,500-7,400 draws), copies in the
card's memory 16.9 -> 9.6 ms a frame, the heaps' records and what is swept 6.8 -> 0.3-1.9 ms.

There was no gap left: the save point had moved (the user played in between, and the title saves
itself), and the branch before the merge run at the new one, beside the merged build in turns (release,
its own pipeline cache), gave 18.7 and 20.4 fps (the submitting thread 45-48 ms) against the merged
build's 23.2 and 23.3 (37 ms), at 5,000-5,150 draws.

`VICTORY_SUBMIT_SPLIT` (main's port of Biskwit/VIctory-reloaded: a submission prepared while a thread of
ours sends the one before), diagnostics A/B at the save point, 5 phases of each of four combinations:
frame 44.6 -> 42.0 ms (median 42.7 -> 40.2), the submitting thread 41.6 -> 38.2 ms, screenshots alike;
`VICTORY_GUARD_AHEAD` again nothing (44.6 / 44.5). On in the launcher.

## Glitter in windows after the merge (`VICTORY_RAYMISS_CLEAR`)

At the new save point the merged build drew car and shop windows with a red, green and purple glitter
(Series S profile), which the branch before the merge did not (screenshots of the same spot, 2026-11-29).
The cause came with main: e2d7854e (2026-11-27) leaves the reflections' miss program (`CS_RayMiss`) out for
opaque and transparent surfaces, against the white grain it put on floors. Without the ray-tracing
structures that program is what writes the texels of every reflection ray the screen-space passes resolve
nothing for (it fills the half-size reflections image with the sky's light, and `CS_ResolveScreenSpace`
writes over it where it finds something). Left out, those texels kept whatever the memory held, and with
the transient render targets sharing memory (`VICTORY_ALIAS_TARGETS`, on by default) that is another
target's bytes. Glass, which is smooth, shows that image sharpest. Upstream has the same reports (#2464,
"Series S: red, green and purple speckle on all glass", Series X a white frost; #2139, #2233, #2440,
#1976), with two workarounds: `VICTORY_ALIAS_TARGETS=0` (uploads 39 MB / 13 ms a frame -> 55 MB / 21.5 ms
on an RTX 4080 SUPER) and `VICTORY_RAYMISS_KEEP=1` (the grain back on the floors).

Now the image is cleared in the program's place where it is left out (`draw.rs`, `clear_sky_miss`;
`ambient.rs`, `clear_miss`): those texels get no reflected light instead of old bytes. One run with
`VICTORY_AB=8,VICTORY_RAYMISS_CLEAR` (diagnostics, a street corner at dusk, sixteen shots 5 s apart, the
player standing): in the shots of the phases without it a shop window has a magenta patch and a glass door
green and yellow speckle; in those with it the glass is clean, the rest of the picture alike. Frame times
71.3 against 71.0 ms (means of the phases' medians, two outlying phases left out; within the noise).
`VICTORY_RAYMISS_CLEAR=0` leaves the image as it was.

Ruled out on the way, each in screenshots with the glitter: `VICTORY_WIDE_PIECES=0`; the texture switches
as before the merge (`POOL_SMALL=0`, `LEVELS_ON_DEMAND=0`, `TEXTURE_STAGE_MS=16`, `CARD_AWAKE=1`,
`RELAY=2`); the reflection estimate off (`VICTORY_AMBIENT_SPECULAR=0`); no wave-wide form
(`VICTORY_WAVE_WIDE_FALLBACK=0`); rays missing every node (`VICTORY_BVH_MISS=1`), alone and with the NaN
scrub (`VICTORY_NAN_SCRUB=1`).

Seen on the way: `victory play` (`apps/victory/src/play.rs`) and `scripts/play-foxhound.ps1` no longer start
the title alike (upstream #2323 found the same); measured in the next section.

## The launcher against `victory play`, and main's hotfix without folding

`victory play` sets what the launcher did not: `VICTORY_BVH_MISS=1`, `VICTORY_NAN_SCRUB=1`,
`VICTORY_SAMPLED_MARKS=1`, `VICTORY_POOL_SMALL=0`, `VICTORY_TEXTURE_CATCHUP=1`, `VICTORY_TEXTURE_STAGE_MS=24`,
`VICTORY_AMBIENT_AIR=1`, and the reflection estimate (`VICTORY_AMBIENT_SPECULAR`) off. Its
`VICTORY_LEVELS_ON_DEMAND=0`, `VICTORY_SAMPLED_EVICT=0` and `VICTORY_RELAY=2` are what the launcher gets
anyway on a 16 GB card (`auto` turns the levels on only up to an 8 GiB budget; the eviction is off unless
asked for; the relay runs unless told not to).

Release, the save point, in turns (2026-11-29, before main's hotfix): A, the launcher as it was, 18.3 and
18.3 fps; B, with all of play.rs's switches but the reflection estimate kept, 14.0 and 9.7; C, play.rs's as
they are, 6.9 and 7.2. B and C kept their translations in a cache of their own (`VICTORY_CACHE_DIR`). B took
2.7 GB more of the card's memory (12.2 against 9.5 GB in use) and 3.5 GB more committed by the PC (29
against 25.5 GB), with ten times the memory-pressure lines. C's figures say nothing: with the reflection
estimate off the title runs passes it otherwise does not, whose pipelines no run had made, and frames took
about a second each while they were made. Noisy even so: at this save point the camera moved on its own
(1,300 to 10,900 draws within a run), and frame generation makes no frames while the window is not in front
("DLSS-G disabled: window not focused").

The shader switches alone, on the card, from one frame recorded at the save point (diagnostics,
`docs/replay.md`): the frame's 1,394 shaders translated with each set (`--retranslate`, the title's files
named with `VICTORY_GAME_DIR`) and run turn by turn against the launcher's (`--compare --shaders-b`, nine
loops each): 37.37 ms against 37.16 with `BVH_MISS` and `NAN_SCRUB` (801 of the shaders differ); 37.86
against 37.32 with `SAMPLED_MARKS`. Neither costs card time; the cost of the texture switches is memory.
The replay says nothing of wave64 folding: of its 1,175 pipelines 135 refused the folder's shaders and ran
as recorded, and its pictures are black (the present path is not in a capture).

Main's hotfix v2026.11.29.02 turned wave64 folding off by default (5c262d7b: on many cards the folded
programs cost much card time). Here every release run without it lost the device, `DXGI_ERROR_DEVICE_HUNG`
43, 73 and 92 s into the world (one of them the build before the hotfix with `VICTORY_WAVE_FOLDED=0`), and
none of ten with it on did; upstream #3050 has the same on an RTX 5080 (a hang every 40-190 s, 28.03
stable). A run that lost its device goes on counting frames (every fence then reads `u64::MAX`), so its fps
lines mean nothing: a "faster without folding" 21.3 fps was that.

Main's v2026.11.29.03 (05d1c564) has since brought folding back by default for the programs that the plain
retries and the local-wave idiom do not take, before the deep skips, wave-wide branches and approximate
forms (foliage flickered from an empty cache). That default was not measured here; `VICTORY_WAVE_FOLDED=1`
still folds first, which is what ran without a lost device.

So the launcher now sets `VICTORY_WAVE_FOLDED=1`, `VICTORY_BVH_MISS=1` and `VICTORY_NAN_SCRUB=1`, and keeps its
texture switches and the reflection estimate (the garbage colours that turned it off in play.rs came with
the aliasing main has now turned off, 4ffb47bb, and with the miss image `VICTORY_RAYMISS_CLEAR` fills). With
that, on the hotfix build (the cache preloaded first): three runs, 5, 5 and 2 minutes in the world, no device
lost; 20.6 and 15.0 fps rendered (medians 21.2 and 19.3; the second with 8,800 draws a frame, the idle
camera flying around the house), frame generation idle as the window had no focus. Eight screenshots:
vegetation green, glass and water clean.
