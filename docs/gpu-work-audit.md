# The layer's own work on the card: what is left, and why it is not 30 fps

Written 2026-11-28 against `perf/gpu`. The figures are the run in
`work/run-fgoff.out.err` - RTX 4070 Ti, 2560x1440, Series X, DLSS Quality,
`VICTORY_FRAMEGEN=0`, `VICTORY_FRAME_INTERVAL_US=1000` - 18.9 fps / 54.1 ms
median, read with the run's own summary lines rather than a new run.

## What the frame is

Of the samples with 7,000 draws a frame and more (120 of 184): **19.1 fps,
53.2 ms a frame, the card 86 % busy by its own clock** - 45.8 ms of that frame
is work on the card, and 5,784 draws (average) plus 6,695 indirect executions
and 21,434 indirect groups are what it is made of. The layer's own commands are
in the same frame; the rest of the frame is the submitting thread's 37 ms,
which the card waits behind.

## The layer's own commands, per frame

| what | per frame | where it is said |
|---|---|---|
| copies into the buffer between (the card's steps) | **2,357** (max 4,840), 3.1 MB in 1.3 KB copies | `host::card_steps` line |
| fills those copies carry | 7,609 (max 15,826) | same |
| sends of changed title bytes to copies in the card's memory | 566 runs (max 1,060), 30 MB | `VICTORY_SEND_OWN` line |
| pieces fetched back from copies in the card's memory | 243 | `land` line |
| hash passes over those copies | 206 over 347 pieces | "our passes over copies in the card's memory" |
| compare passes over them | 387 | same |
| depth twin copies | 10 | frame line |
| the layer's full-screen passes | the stand-in for the indirect light only (`ambient.rs`) | `VICTORY_AMBIENT` |

That is ~3,800 card commands against the title's ~12,500, but they are the
cheap ones: an average of 2.9 us a command over the whole frame (45.8 ms for
~16,300), where a 1.3 KB copy or a one-piece dispatch is nearer 1 us than 3.
**So the layer's whole share of the card is 3-5 ms of a 53 ms frame** - call
it 4 ms. Taking every one of those 3,800 commands away would give about 49 ms,
21 fps: not 30. **30 fps needs 33 ms, which is 13 ms less than the title's own
draws take**, so no amount of removing work the layer itself adds gets there.

## What was done: the copies off 256 bytes (`VICTORY_CARD_STEPS_ALIGN`)

The card's steps take a fill onto the card by copying its bytes into a buffer
of ours (the buffer between) and pointing the fill's descriptor slot at them.
A slot is a constant buffer view, whose address must be on 256 bytes, so
`lay_out` (`host/card_steps.rs`) only ever joined places whose *title* address
was on 256 bytes; a place off them got a copy of its own at an aligned offset.

The title's constant buffers lie in a ring a multiple of 256 bytes apart, from
a base of its own choosing - and the console needs only 16-byte alignment
(`draw.rs` `constant_bytes`, `descriptor::host`'s warning of the views the host
would make off them). A ring off 256 bytes therefore cost **one copy command
per constant buffer**: 7,609 fills, 2,357 copies of 1.3 KB, 3.1 MB - command
time, not bytes.

Now a place off 256 bytes joins a run of places whose addresses agree with it
in the low eight bits: its offset from the run's start is a multiple of 256, so
it lies on 256 bytes here exactly when the run's first place does. The bytes
each slot shows are the same bytes, at the same 256-byte offsets, and each
place still lies as far from its run's start as its address does - only the
number of copies and their rows change. A run also stops at 256 KiB
(`SPAN_MOST`) and joining never takes a submission past the 4 MB buffer
between, so the gaps copied over stay a small part of what a frame moves.

`VICTORY_CARD_STEPS_ALIGN=0` puts the old layout back (a copy of its own for
each such place). On by default.

Expected: the 2,357 copies become a copy per run - a few hundred at most, and
in the ring's case tens - so **1.5-2 ms of the card's time a frame**, at ~1 us
a small command. The copies' bytes do not grow (the ring's gaps are ~0x70).

## What is provably redundant, and what is not

1. **Indirect executions are not joinable - proven, and the lever is dead.**
   `VICTORY_INDIRECT_MERGE=1` would record one `ExecuteIndirect` of several
   records; in all 142 samples of the run, **0 of 6,695 executions a frame
   could join** the one before them (2,317 after the title changed their
   binding, 879 another kind or pipeline, 188 after a title call that records).
   report-forensics' target 5 ("merging and trimming empty/short dispatches")
   has no headroom on this title. The clamps are already amortised as well:
   3 of 6,695 executions needed a pass of their own (`VICTORY_INDIRECT_BATCH=2`,
   `VICTORY_INDIRECT_WINDOW=1`).

2. **State-change overhead is already elided, and the residue has no repeats.**
   Per list, the library sets descriptor heaps only when they change
   (`draw.rs:1885`), the root signature only when it changes (`:1933`) and the
   pipeline only when it changes (`:1946`). Root *arguments* are re-emitted per
   draw (`draw.rs:1990-2152`), but they are new every time: the run reports
   **15,463 new records of draws' tables and 14,198 new mirrored records a
   frame**, 2.7 a draw, so the table offsets and buffer addresses a draw binds
   differ from the one before. Eliding binds identical to the current one -
   the register cache `VICTORY_SPANS_QUICK` gives view slots - would find
   nothing to elide here.

3. **The write half of the card's steps is never executed.** `To::Copy` and
   `To::Buffer` (the copies *out* of the buffer between into a host copy) are
   **0.00 a frame**; every step is a `To::Slot`, a descriptor repointed at
   bytes already on the card. Nothing to remove there.

4. **Nothing else is a whole pass.** The only full-screen pass the layer adds
   is the stand-in for the indirect light, which the picture depends on
   (`VICTORY_AMBIENT`); `compose.rs` records only for Series S's two planes;
   the colour-without-the-interface copy needs frame generation
   (`streamline.rs:1034`: proxied and ready), so with FG off it is not
   recorded; the panel and the FPS line are off or one text draw.

5. **Bits that are provably dead but too small to touch.** A depth twin is
   copied into its depth texture before a clear even when the clear covers the
   whole resource and both planes (`list.rs:1546`), where the clear writes over
   what the copy brought; the run clears depth 1,202 times in ~2,000 frames -
   0.6 a frame, under 0.02 ms.

6. **The one candidate left above 0.5 ms, and why it was not touched.** Every
   barrier of the title's that names a buffer becomes a *global* UAV barrier
   (`list.rs:915-923`), because a host copy is not a resource the barrier can
   name. Narrowing it to the host copy - or skipping it when no shader write
   has been recorded since the last flush - needs the set of "what may have
   been written since" to be complete across root views, tables, the card's
   steps, the sends and memory by address. A hole in it is a lost write, the
   fault this project has paid for before (`findings.md`, "a rare lost write"),
   and it is not provable by reading.

7. **The texture pass's refusal path is CPU, not the card.** report-gpu item 1
   (`draw.rs:3372-3399`: a 48 KiB fingerprint and a mapped-bytes walk a slot,
   then `Told::Held` when the card has no room) records nothing on the card
   and so is not this audit's - it is the preparing thread's 6 ms.

## The experiment this suggests

`VICTORY_CARD_STEPS=0` against the launcher's `=2`, same scene, one run each.
The card's steps put the copies above on the card to keep the submitting
thread from waiting; if the frame does not rise when they are off, they are
buying nothing and can go. The line to watch is "steps done on the card instead
of waiting for flights" (it prints 0 with the switch off) against "the card's
clock per frame" and the frame's median: with the thread at 37 ms of a 53 ms
frame there is 16 ms of headroom to spend before the card's time is what the
frame is.
