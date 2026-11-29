# Back reads: who touches what comes back from the card

A diagnostic for the memory bridge (diagnostics builds only:
`cargo build --locked --profile diag -p victory --features diagnostics`). The layer copies what
shaders wrote back into title memory (landings and merges), and copies title memory up to the
card (refreshes). This counts, per frame and per host copy, what happens to each 64 KiB page of
title memory between one store and the next, and what the refreshes do: so that a change to the
bridge can start from which buffers waste copies, and what kind they are.

It complements `VICTORY_LAND_READS` (`crates/victory-gpu/src/land/reads.rs`): that one makes
landed pages no-access and counts the faults (exact about reads and writes, at a fault a page);
this one changes no protection, takes a sample of stored pages out of the working set and asks
Windows later which came back (one soft fault a touched page), and adds the per-buffer table.

Ported from Dathinel/victory-4gb (`backreads.rs`), adapted to this tree's stores (landings
through `crate::land`, merges through `shadow::put_changed`, both at the title's addresses or a
view of ours) and extended with the switches below.

## Switches

All are read once, off unless set, and do nothing in a release build.

| Switch | What it adds |
|---|---|
| `VICTORY_BACK_READS=1` | the counts: stores, the readers of ours that took each stored page before its next store, the title's writes the guards saw |
| `VICTORY_BACK_READS=2` | also looks at one stored page in 8: taken out of the working set after the store, then asked whether anything touched it (untouched / written by the title / touched by readers of ours only / touched by something else, which is the title's own reads at most) |
| `VICTORY_BACK_READS=alt` | twenty seconds of `2`, twenty of `1`, in turn, so the looks' own cost shows in the frame log |
| `VICTORY_BACK_READS_KIND=1` | what each buffer of the table is: a title buffer or a window of memory outside buffers; its copy in card memory, in card memory the CPU maps, write-combined title memory, in place, written by shaders |
| `VICTORY_BACK_READS_TIME=1` | CPU time of each buffer's merges and landings, looks for title bytes under flights, and refreshes (summed over threads); the table is ranked by time, not bytes |
| `VICTORY_BACK_READS_WRITES=1` | the title's writes after a store where no guard tells them: by the journal on write-watched memory (the first asking that finds the page written after our store is the store itself, so this is a lower bound) and by write faults on guarded memory (never ours: our stores open the guard first) |
| `VICTORY_REFRESH_WATCH=1` | the other way: per buffer, the refreshes that ran, those that copied nothing, the bytes copied; works without `VICTORY_BACK_READS` |
| `VICTORY_BACK_READS_SCENE=1` | the interval's frame rate and draws a frame in each summary, so a heavy street and a quiet room are told apart |
| `VICTORY_BACK_READS_CSV=<file>` | every summary also as rows of a CSV file: one per buffer and interval (sums over the interval) and one `all` row |

## Reading it

Every 256 frames a line "what came back from the card and who touched it, per frame over N
frames", and every eighth such line (and at exit) a table of the ten buffers with the most bytes
(or CPU time) since the start. Words used:

- *stores*: stretches of title memory a landing or merge wrote (inside one 64 KiB page);
  *again*: of a page stored a frame before or in the same frame.
- *taken meanwhile by*: readers of ours that read the stored page before its next store (its own
  copy's refresh, another copy's refresh, another merge, the look for title bytes under flights,
  others).
- *looked at*: of the sampled stores, what the working set showed at the end: *untouched*
  (nothing touched it), *written by the title*, *touched with readers of ours and no write*,
  *touched by something else* (the most the title's own code can have read).

What it cannot tell: who touched a page (a touch with no hook of ours and no write is "something
else"), reads by the card, and reads through another view of the same pages. Two pages may share
a slot of the write notes (`VICTORY_BACK_READS_WRITES`); it is a diagnostic.

## First run (this PC: Ryzen 7 5800X, RTX 5060 Ti 16 GB, Series X 2560x1440, DLSS performance,
frame generation 2x; standing in a house, ~7,000 draws a frame, 17 fps)

Per frame: 5.3 MB stored back in 307 stretches, 80 % of a page stored the frame before; of the
looked-at stores 38 % untouched, 43 % touched by readers of ours only, 18 % written by the title,
none touched by anything else; 1,144 refreshes, 49 % of them copying nothing, 49 MB copied up.
One 174 MB title buffer (copy in card memory, written by shaders) took half of all bytes stored.
