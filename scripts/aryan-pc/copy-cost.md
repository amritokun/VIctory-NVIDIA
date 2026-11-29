# Copy cost on 829188e9: what the frame line measures, a split of "copies", one switch

Worktree `/home/claude/wt-copy`, branch `claude-copy`, commits `cc59dc59` and `7287489f` on top of `829188e9`.
Patch: `/home/claude/out/copy-cost.patch` (`git diff 829188e9..HEAD`; `host.rs`, `shadow.rs`).
Nothing was built or run on Windows. The new code was not compiled as part of the crate:
`host` is `cfg(windows)` and the proxy refused the msvc `rust-std` download. A standalone copy of
the new line, the counters and the accounting loop compiled with `rustc 1.97 --edition 2024 -D warnings`.
Line numbers are for 829188e9 unless HEAD is named.

## 1. What the frame line measures (829188e9)

The frame line is built at `host.rs:14229-14239` from counters swapped at `13813-13822`.

| Field | Counter | What it is |
|---|---|---|
| `preparing` | `SUBMISSION_US[0]` (`host.rs:995`) | The submitting thread's time from a submission's start to its send, less its settles (`9012`, `9108`, `9195`). |
| `on the GPU` | `SUBMISSION_US[1]` | Waits for the card on the submitting thread: per-submission waits (`9196`), settles (`8513`). With the relay on, also every `relay_wait` for landings (`5687`). |
| `copies X ms Y MB` | `PREPARING[0]`, `[1]` (`1108`) | See below. |
| `textures` | `PREPARING[2]`, `[3]` | Texture staging refreshes, plus movie planes (`11522`). |
| `copying back X ms Y MB` | `COPY_BACK[0]`, `[1]` (`1001`) | See below. |

### "copying back"

The relay is on by default: `shadow::relay()` is true unless `VICTORY_RELAY` is set
(`shadow.rs:1603`), so `late_stage() == 3` (`host.rs:3975`). No launcher sets
`VICTORY_RELAY` (`play-foxhound.ps1:120` only names it in a comment). Please confirm that
his log has "what shaders wrote is copied back by a thread of its own" (`host.rs:5629`).

With the relay on:

- **Whose time it is.** `COPY_BACK[0]` is the `victory-relay` thread's time in
  `relay_land`: from the landing's start to the end of `copy_back_done` (`host.rs:7833` to
  `7902`). That thread runs beside the submitting thread, so **its 11.3 ms is not serial frame
  time**. Other threads pay for it only when they wait for a landing. Those waits are in
  "on the GPU" (4.6 ms in his line) and in the release line "submissions sent ahead per frame
  ... ms waiting for the card in them" (`late_line`, `6089`).
- **What it contains:**
  - the gathering of the pieces to fetch;
  - the fetch from card-side copies, *including its wait for the copy queue* (`relay_card_back`);
  - `find_all`, the scan of declared ranges of copies in the PC's memory (`6018`);
  - the merges (`safecopy::merge`, through `land::each`);
  - `copy_back_done`.
- **What it does not contain:** the idle wait for the next flight's fence (`RELAY_STATS[2]`,
  `5969`), and read-backs, bottom-of-pipe writes and signals. Those are after `7902`.
- **The MB is bytes put, not bytes scanned or fetched.** It is the bytes that differed and
  were merged (`6064`, `8169`). So "11 ms for 1.3 MB" says nothing about speed per byte. The
  time follows what was fetched and scanned, and the audit's figure is "98 MB fetched to put 16".
- **Which part dominates is already in every release log.** No new counter was needed:
  - "the relay per frame": `r[3]` is the ms waiting for fetches of card copies' pieces, `r[4]`
    the whole landing (`host.rs:6164-6176`).
  - "landing per frame (VICTORY_LAND=...)" (`land.rs:154`): which pieces to fetch; the scan
    beside the fetch and after it; merging what was fetched (wall time and all threads); merging
    the others; waiting for the title's bytes going in (the lock); opening or noting guards;
    ranges done with; read-backs; telling the title.
  - Reading them: copying back ≈ fetch wait (`r[3]`) + gather + scan after the fetch + merge
    card + merge others + done. Over 5 ms with `VICTORY_RELAY_TIMING`, "slow relay landing"
    gives the same split per landing (`8013`).
  - The write watch (GetWriteWatch) is not asked in a landing. The landing's cost of the guards
    is the "opening or noting guards" figure.

Without the relay (`VICTORY_RELAY=0`), copying back is `card_back` plus `hand_back` on the
submitting thread (`9229-9253`). `card_back` includes the fetch and its
`WaitForSingleObject` (`8094-8114`).

### "copies"

`PREPARING[0]` is added to in these places:

- `run_deferred`: its title copies, placed copies and fills, each timed (`11385-11530`);
- `Batch::update`, each refresh (`12406-12416`);
- `Batch::fill`, the fills done together (`12624`);
- `flush_all`: the look for refreshes that copy nothing in light mode (`12683`), the sift
  (`12692`), the asking ahead (`12713`), and the wide refreshes, corrected to wall time
  (`12751`);
- `refresh_front` and `refresh_ahead`, which replace the threads' sum with wall time
  (`12547-12550`, `12596`).

Three things make the figure hard to read:

1. **It counts some time twice.** The timer of a title copy starts before `batch.fill()` and
   `batch.title_written()` (`host.rs:11387-11393`). So does a placed copy's (`11436-11443`).
   `fill()` adds its own time (`12624`), and `title_written` → `flush` → `flush_all`/`update`
   add theirs. The copy's elapsed time then includes all of that again (`11527`, `11530`).
   - With `VICTORY_WIDE_FILLS` on by default (`12241`), every batch of fills that a following
     title copy flushes is counted twice. The doc says they are "7,000 to 12,000 a frame ... 5 ms".
   - The same holds for every refresh flush that a title copy triggers.
   - `SPLIT[7]`, "copies and fills" in the "preparing per frame" line, has the same double
     count. Its text half says so: "the refreshes before copies among them".
2. **Texture refreshes done in front of a submission are counted as copies.** `refresh_front`
   takes their time out of `PREPARING[2]` and puts the whole wall time into `PREPARING[0]`
   (`12547-12550`).
3. **Per-call truncation to µs.** In `Batch::update` (`12410`), a refresh under 1 µs counts as
   0 on the serial paths (`flush_one`, small flushes).

What is not in "copies":

- the submission's one asking of the write watch (`SPLIT[0]`);
- snapshots (`SPLIT[3]`);
- the second copy of what goes up, into the submission's own memory. That is
  `send::STATS[3]`, in the release line "bytes of submissions' own sent up per frame
  (VICTORY_SEND_OWN) ... ms taking them out of the CPU sides" (`6186-6194`).

Every one of these is in the "preparing per frame, the submitting thread" line (`11733`).

## 2. What was added (all in `host.rs` unless named)

**A new INFO line every second, in every build:** "the frame line's copies per frame, by kind ...".
- `copy_split_line`, at HEAD `host.rs:1164`. It is called beside `submit_split_line` (HEAD `14006`).
- Counters: `COPY_SPLIT` at HEAD `1130`, with its places in `mod copy_at`.

What the line gives, per frame:
- **refreshes**, with count, ms and MB for each of six kinds of copy.
  - The kinds come from `Shadow::refresh_kind`, at HEAD `shadow.rs:6796`:
    - windows in card memory the CPU maps (`VICTORY_WINDOWS_BAR_MB`);
    - buffers there (`VICTORY_WC_BAR`);
    - copies with two sides;
    - windows in the PC's memory;
    - write-combined title memory with one side;
    - others.
  - The kind is read without asking anything: `wc` is peeked with `load`, never through
    `write_combined()`, which queries and logs.
  - Times are nanoseconds, summed over the threads that did them.
- **asking the write watch ahead** (in `flush_all` and `refresh_front`) and **looking for those
  that copy nothing** (the light flush's look, the sift, and the front pass's look).
- **title copies, placed copies, fills one at a time**: count, the copy itself in ms, MB.
  These are summed locally in `run_deferred` and added once per list.
- **fills together**: fills, batches, ms.
- **textures refreshed in front of submissions**: how many, and their thread-summed ms. These are
  counted in copies and not in textures (finding 2 above).
- **"ms of fills and refreshes that title and placed copies did first are in the frame line's
  copies twice"**.

How to read it:
- The true copies time ≈ frame-line copies − the "twice" figure. A small remainder is left
  uncounted (`ask_ahead_done`, bookkeeping).
- Parts + front textures ≈ copies − twice. Refreshes and front textures are thread sums, while
  copies takes the front pass and wide flushes at wall time. So with wide threads, the left
  side can exceed the right; on one thread they match.
- **The frame line itself is unchanged**, so his 17.6 ms baseline stays comparable.

What it costs: one more clock read per title copy, two per placed copy, and three relaxed
`fetch_add`s per refresh. That is on the order of a few hundred µs a frame at "some 13,000 copies
and fills a frame" (`11376`). This is an estimate, not a measurement.

**Unit test:** `shadow.rs` `refresh_kind_tests::a_copy_is_named_by_its_sides_and_its_memory`,
at HEAD `shadow.rs:4689`, built on `Shadow::unbacked`.

## 3. The switch: `VICTORY_SKIP_AHEAD_SNAP=1` (off by default)

`skip_ahead_snap()` is at HEAD `host.rs:12931`. It reads `crate::asked_for!`, so with the `ab`
feature it can also be flipped under `VICTORY_AB`.

**What it changes.** `Batch::ahead_snap` is filled at every light flush (`flush_all`,
`12674`) and in `refresh_front` when it asks ahead (`12525`). Each fill takes the journal's read
lock and copies the journal's whole `ahead` list (`watch.rs:228-231`). Nothing reads it:

- the only reader, `Shadow::nothing_new_with` (`shadow.rs:6319`), has no callers in the tree;
- the binding `let ahead_snap = &self.ahead_snap;` (`12527`) is never used.

The switch leaves out the two fills. **Same rendering, by construction**: no copy, answer or
order changes.

**Expected effect: small, size unknown.** It saves one RwLock read and one copy of a list that
grows with the submission's askings, per non-empty light flush. It should show as a drop in
"looking for those that copy nothing", plus less waiting of title-thread write notes behind
the read lock. My guess is under 1 ms a frame, and it may be noise. Confidence that it is
harmless: high. Confidence that it is measurable: low.

**No unit test toggles it**: the value is read once per process. To cover the switched path,
run `VICTORY_SKIP_AHEAD_SNAP=1 cargo test -p victory-gpu refresh_tests` beside the plain run.
`refreshed_ranges_hold_title_memory` checks that refreshed ranges hold title memory.

**Why this and not a bigger change (candidates looked at):**
- **Avoiding the double copy title → CPU side → submission memory (audit 3.1).** `host/send.rs:1-20`
  says it exists so that a submission in the air reads the bytes it was prepared with. Removing
  it changes results. Not low risk.
- **Flushing only the refreshes that overlap a title copy's destination (batching small flushes).**
  This tree has several addresses for the same physical pages (soft views, DirectStorage page
  writes, views), so a VA-overlap test can miss a write and change what the card reads. Rejected.
- **Per-list summaries (4.3 item 5).** The audit's own model in 10.4 puts the step walks at
  about 3 µs a submission, against 117 µs of asking and 253 µs of flushes. Medium risk for little.
- **Allocations per refresh.**
  - `send_changed` is off by default (`shadow.rs:3945`), so the per-page `Vec` of
    `word_runs_and_update` is not on the default path.
  - `copy_stale` allocates `runs`, `again_at` and `stamp` only when it pushes, and
    `update_ranges`' `busy` collects nothing in the common case.
  - Not worth a switch without a count.
- **Per-draw hashing and allocation (4.3 item 8).** That is on the list threads, not in
  preparing. Out of scope for this frame line.

**Existing off-by-default switches worth an A/B before any new code.** Each one's doc says it
gives the same answer or only more copying; I did not re-derive that:

- `VICTORY_NEW_BATCH=1`: one journal read for a flush's looks (`shadow.rs:2638-2646`);
- `VICTORY_FLUSH_SIFT=1` (`host.rs:12772`);
- `VICTORY_FRONT_SIFT=1` (`12009`).

All three act on what the new line calls "looking for those that copy nothing".

## 4. `VICTORY_WINDOWS_BAR_MB` and `VICTORY_WC_BAR` on a 12 GB card

**Defaults on his PC: both off.**
- `window_mapped_most` (`shadow.rs:776-796`) defaults to 4096 only when the shared budget is
  under 10 GiB (`residency.rs:220`), and to 3072 under 24 GiB of RAM (`residency.rs:275`). He
  has 32 GB, so the default is 0.
- `VICTORY_WC_BAR` is unset, so nothing (`shadow.rs:3877-3883`).

**`VICTORY_WC_BAR=1` does nothing without `VICTORY_WC_NO_BACK=1`.** It takes the `WC_NO_BACK`
cutoff (`wc_bar_allowed`). `play-foxhound.ps1:130` and `victory play` (`play.rs:81-82`) set
`WC_NO_BACK=1` with `MIN_KB=1024`. Check that his launcher is one of those.

**`VICTORY_WC_BAR=2` must not be tested.** It ignores the cutoff. Mapped buffers that are not
windows never come back (`shadow.rs:5332`, `5354`), which is the same hazard as
`WC_NO_BACK_MIN_KB=0` (black cutscenes).

**Guards. Both are checked only when a copy is made:**
- **Windows:**
  - refused if `used + size > budget * 0.8` of the local budget (`shadow.rs:809-812`);
  - capped by the MB value (`814`);
  - if `mapped_card_buffer` fails, it falls back to the normal window (`818-821`).
- **WC buffers:**
  - the same 80% gate (`3893-3896`);
  - under 1 GiB each (`3889`);
  - counted in `CARD_BYTES[0]` against `card_limits()`, the same cap as two-sided card copies
    (`3898`), so they take room from those rather than adding to it;
  - on refusal they fall back to two sides or to PC memory.
- **Nothing is evicted when pressure comes later.** Mapped copies made early stay until the
  copy is let go. Textures and frame-generation buffers that come after them find less room.
  So they degrade by refusing to make more mapped copies, not by giving any back.
- With frame generation at 3x and DLSS on 12 GB, the 80% gate may refuse most of them. That is
  safe, but it means the A/B measures nothing. Run frame gen off first.

**CPU reads of BAR memory.**
- A refresh of a mapped copy is `take` → `copy`, which only writes the mapping (`card` is None).
- `take_landed` and the compare paths require `card.is_some()`.
- `refresh_check` reads, but only with `VICTORY_REFRESH_CHECK=1`. Do not combine it.
- I did not find a default path that reads `data` of a mapped copy. If the new line's "windows
  in card memory the CPU maps" or "buffers there" show much more ms per MB than the PC-memory
  kinds, that would say otherwise.

**How to see that a switch took effect:**
- "a write-combined buffer's host copy is in card memory the CPU maps" at INFO, once per buffer;
- refreshes counted under the first two kinds of the new line;
- the total of card-side bytes in "host copies in the card's memory: N copies X MB" (`14212`;
  it includes the mapped windows).

**Values to test:**
- A: baseline.
- B: `VICTORY_WC_BAR=1`, which keeps `WC_NO_BACK=1` and `MIN_KB=1024`. Same card bytes as
  the two-sided copies it replaces, less PC memory, no sends, no hashes.
- C: B plus `VICTORY_WINDOWS_BAR_MB=1024`.
- D: B plus `VICTORY_WINDOWS_BAR_MB=2048`.

Stop going higher at the first sign of texture pressure: textures that stay blurry, or more
"refused" in the memory lines.

## 5. Upstream

`git fetch` done. `829188e9..origin/main` is one commit, `55d06914` (the spam workflow,
`.github/workflows/spam.yml`). Nothing to cherry-pick for preparing or copies.

## 6. A/B test list

Hold these fixed: one scene (the same spot, standing, then the same short drive), DLSS quality,
1440p, and **frame gen off first**, then repeat the winner with 3x. Run at least 30 s per arm,
alternate the arms twice (A B A B), and compare medians of the per-second lines. Before each
arm, check the card-clock line: "the card about N% busy" low and the submitting thread working
mean the CPU side is the bound.

0. **The instrumentation's own cost:** 829188e9 against HEAD, no switches set. If the medians
   differ beyond noise, that is what the always-on counters cost. Read every later arm
   against HEAD, not 829188e9.
1. **Baseline on HEAD** (no switch). This gives the first reading of the new line. The figures
   that pick the next change:
   - copies − twice;
   - the largest refresh kind;
   - asking ahead ms;
   - looking ms;
   - fills.
2. `VICTORY_SKIP_AHEAD_SNAP=1`. Expect: "looking for those that copy nothing" down; nothing else changes.
3. `VICTORY_NEW_BATCH=1`.
4. `VICTORY_FLUSH_SIFT=1`, then `VICTORY_FRONT_SIFT=1`.
5. `VICTORY_WC_BAR=1` (with `WC_NO_BACK=1` and `MIN_KB=1024` as the launcher has them).
6. 5 plus `VICTORY_WINDOWS_BAR_MB=1024`, then `=2048`.

For copying back:
- `VICTORY_LAND_THREADS=2` and `=6` around the default of 4 on 16 threads (`land.rs:55`).
- Read `r[3]` against the merge times first: if the fetch wait dominates, threads will not help.

## 7. Compile-risk spots (HEAD)

- **`host.rs:11469-11555`, `run_deferred`:**
  - The match now yields `(Instant, usize, Duration, usize)`.
  - The three `continue` arms are unchanged.
  - `let part: &mut [u64; 3] = &mut parts[part];` shadows the `usize` index; the RHS is
    evaluated first.
- **`mod copy_at` (`host.rs:1133`).** Locals named `copied` remain in `run_deferred` and
  `Batch::update`. The module was named `copy_at` so that no path shares a name with a local.
  A `fn split` exists at `host.rs:5352`, hence not `split`.
- **`tracing::info!` in `copy_split_line`.** It has 17 positional arguments and one inline
  `{count:.0}`. This was checked in the standalone compile.
- **`shadow.rs` `refresh_kind`** uses `usize::from(bool)`, and the `mapped`, `window` and `wc`
  fields.
- **The test module** uses `Shadow::unbacked` (`cfg(test)`) and the private `wc`.
- **Clippy:** nothing new that I know of. The existing unused `ahead_snap` binding at `12527`
  (now HEAD `12645`) was left as it was. Run both clippy gates.
