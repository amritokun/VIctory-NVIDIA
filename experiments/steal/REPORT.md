# Structured parallel patterns in a unified-memory port

## Summary

Ordering the work beats stealing it. In the pool that refreshes the host copies of title memory, handing chunks out largest first from the shared counter is faster than the plain counter in 36 of 180 benchmark configurations and slower in 9, with a geometric-mean time ratio of 0.973. Work stealing with cost-balanced shares is faster in 19 and slower in 34 (ratio 1.009). An automatic rule that orders the work only when a task has at least four chunks per thread and a largest chunk at least four times the mean is faster in 33 configurations and slower in 7, with a ratio of 0.975 and a best case of 0.68. The rule is published as the opt-in mode `VICTORY_WIDE_STEAL=auto` in pull request trustno1-coder/VIctory-NVIDIA#2252.

The patterns come from the course notes on structured parallel programming (SPM): farm, auto-scheduling and job stealing, map, reduce and prefix scan, stencil, map fusion, triple buffering, data locality, false sharing, arenas, and Amdahl's law.

## The problem: two memories where the console has one

The console runs the title on one memory that the CPU and the GPU share. On a PC with a discrete card the two sides have separate memories, so every byte one side writes and the other reads must be noticed and moved. The compatibility layer keeps a host copy of each title buffer that the GPU reads, finds the 64 KiB pages the title wrote with the Windows write watch, and copies those pages before each submission runs.

The repository's own measurements place the bottleneck on one CPU thread. Of a 55 ms frame on the water, the thread that prepares submissions is busy for 48 ms. Of those, the steps of the command lists take 18 ms, including 10 ms of refreshes of host copies; the steps done on the card take 7 ms; waiting for descriptor records takes 6 ms; asking the write watch takes 5 ms; copies in the card's memory take 4 ms; and putting title bytes under shader writes takes 4 ms. The card is busy for about 41 ms of the same frame.

Amdahl's law bounds what any change to the refresh work can achieve. Refreshes and write-watch askings together are about 15 ms of the 48 ms thread, so removing them entirely would leave a thread of about 33 ms.

## Patterns already in the layer

Most of the patterns in the notes were already present before this work. Table 1 maps each pattern to the code that implements it.

**Table 1.** Patterns from the notes and where the layer already uses them.

| Pattern (notes) | In the layer | Switch |
|---|---|---|
| Farm of kept threads | the "wide" pool, 3/8 of the logical processors (2 to 8 threads) | `VICTORY_WIDE_THREADS` |
| Auto-scheduling | the wide pool's threads take chunks from one shared counter | — |
| Reduce | adjacent stale pages merged into runs (`copy_stale`) | — |
| Reduce of kernel calls | one write-watch asking per submission, ranges closer than 8 MiB merged | `VICTORY_ASK_ONCE` |
| Triple buffering, communication hiding | submissions overlapped by the relay; the asking begun on its own thread beside the planning | `VICTORY_RELAY`, `VICTORY_ASK_FIRST` |
| Thread pinning | the layer's threads kept on the performance cores | `VICTORY_FAST_CORES` |
| Vectorization | dword comparisons with AVX2 | — |
| Landing on several threads | shader writes merged back into title memory by a pool | `VICTORY_LAND_THREADS` |

Because the counter already schedules dynamically, the question was whether a better scheduling policy shortens the passes of the wide pool.

## Changes to the pool

Four policies for handing out a task's chunks were implemented in a new module, `crates/victory-gpu/src/steal.rs`. They apply to callers that pass a cost per item; the submission's refresh pass passes each refresh's length in bytes. Each refresh writes its own copy, so the order in which threads take them leaves the copied data unchanged.

- **Counter.** The existing policy: one shared counter, chunks in order.
- **Cost shares with stealing** (job stealing note). Each thread starts with a contiguous share of equal cost and takes from its front; a thread that runs dry steals one chunk from the back of a random victim's share. A share is two 32-bit numbers in one word, so a take and a steal are each one compare-and-swap, and shares sit on separate 128-byte lines against false sharing. The shares are cut by a prefix sum of the chunk costs (data-parallel note), computed on the stack.
- **Heaviest first** (auto-scheduling note, "longer activities at the start, then the small ones"). The shared counter hands the chunks out ordered by cost, highest first. This is the longest-processing-time rule, whose result is at most 4/3 of the optimal split. The order lives in a buffer that each thread keeps and reuses, in the manner of a per-thread arena.
- **Auto** (the mode selection of the stencil project, which picks a row-balanced or element-balanced version from the matrix shape). The pool orders the work heaviest first when the task has at least four chunks per thread and the largest chunk costs at least four times the mean, and uses the counter otherwise. The check is one pass over the costs.

A per-task flag carries the chosen policy to the helper threads, so different calls can use different policies.

## Benchmark

The benchmark, `steal_benchmark` in `crates/victory-gpu/src/steal_bench.rs`, runs the pool on synthetic tasks. A job either waits for its cost times 20 µs, which isolates the scheduling, or copies its cost times 64 KiB from a random place in a 1 GiB buffer into a 4 MiB buffer owned by the thread, which adds memory traffic as a refresh does. Costs follow one of three patterns: uniform; head-heavy, where the first 10 % of jobs cost 50 units and the rest 1; and a shuffled power law, where the job of rank r costs max(1, 50/r). Each task has 64, 512 or 4,096 jobs. The pool runs with 1, 2, 4, 8 or 16 helper threads, and each configuration runs once alone and once beside 8 threads that keep the processor busy. These choices give 180 configurations.

Each configuration runs 20 warm-up passes and 200 measured passes. Within every pass the policies run in turn, in a rotating order, so they see the same machine state. A counter per job confirms that every job runs exactly once. The machine is an Intel Core Ultra 9 275HX with 24 logical processors, on AC power with the Balanced power plan.

For each configuration the benchmark reports the median pass time of each policy and its ratio to the counter's median; a ratio below 1 means faster. It also reports the imbalance of a pass, the longest thread time divided by the mean time of all participating threads.

## Results

### Stealing does not pay at these task sizes

Cost shares with stealing are faster than the counter by more than 3 % in 19 configurations and slower in 34, with a geometric-mean ratio of 1.009, as Table 2 shows. Combining stealing with heaviest-first ordering is faster in 33 and slower in 26 (ratio 0.990), and its worst case is 1.51. The losses concentrate on short passes: on uniform copies with 64 jobs, whose passes take tens of microseconds, cost shares take up to 1.29 times the counter's time even though the split allocates nothing.

**Table 2.** Policies against the shared counter, 180 configurations (second sweep).

| Policy | Faster > 3 % | Slower > 3 % | Geometric mean | Best | Worst |
|---|---|---|---|---|---|
| Heaviest first | 36 | 9 | 0.973 | 0.68 | 1.23 |
| Heaviest first with stealing | 33 | 26 | 0.990 | 0.68 | 1.51 |
| Cost shares with stealing | 19 | 34 | 1.009 | 0.81 | 1.29 |

Two variants measured in the first sweep lose in further ways. Stealing from shares of equal count is faster in 32 configurations and slower in 31, and on head-heavy tasks it takes up to 1.18 times the counter's time: the thread that owns the first share holds every heavy job, and stealers take light jobs from the back. Cost shares whose split allocates three vectors per call take up to 1.58 times the counter's time on uniform copies with 64 jobs.

### Heaviest first gains where costs are skewed

Heaviest first gains about 10 % on power-law tasks, with geometric-mean ratios of 0.90 for waiting jobs and 0.91 for copying jobs and a best case of 0.68. On head-heavy tasks it matches the counter (ratios of 1.00), because the counter already hands the heavy jobs out first. It loses only on uniform copies with few jobs, up to 1.23, where the sort adds work without changing the balance. Figure 1 (`v2/figures/ratio_copy_load0.pdf`) shows the four policies on copying jobs with 8 helper threads and no load: heaviest first is the lowest bar in both power-law groups that it wins, and the only policy that stays near 1 on every head-heavy group.

### The automatic rule keeps the gains and removes most losses

Under the automatic rule the pool is faster than the counter in 33 configurations and slower in 7, with a geometric-mean ratio of 0.975 and a best case of 0.68, as Table 3 shows. The gains are the power-law gains of heaviest first. The seven losses are all uniform copies, where the rule keeps the counter, so the added time is the cost of the check itself. The largest is on a 64-job pass with 8 helper threads beside the load, which grows from 35.8 to 41.6 µs; the other six are between 3 and 6 % on passes of 140 µs to 4 ms.

**Table 3.** The automatic rule against the shared counter, by job kind and cost pattern (third sweep).

| Jobs | Costs | Geometric mean | Best | Worst | Faster / slower > 3 % |
|---|---|---|---|---|---|
| waiting | power law | 0.911 | 0.68 | 1.01 | 16 / 0 |
| copying | power law | 0.920 | 0.78 | 1.02 | 17 / 0 |
| waiting | head-heavy | 1.001 | 1.00 | 1.01 | 0 / 0 |
| copying | head-heavy | 1.003 | 0.99 | 1.03 | 0 / 0 |
| waiting | uniform | 1.001 | 0.99 | 1.01 | 0 / 0 |
| copying | uniform | 1.019 | 1.00 | 1.16 | 0 / 7 |

The two thresholds come from the second sweep. With a threshold of four chunks per thread, the rule applied to those data removes every loss larger than 3 % and keeps 32 of the gains; thresholds of 8 and 16 keep 28 and 24. The sweep's costs are either uniform or skewed by a factor of 8.5 or more, so every skew threshold between 2 and 8 selects the same configurations; the rule uses 4.

### When no policy helps

With 16 helper threads and 64 jobs, every policy has an imbalance near 4. A task of 64 indivisible jobs over 17 threads cannot be balanced by reordering or stealing.

## Patterns that do not fit

**Map fusion of the write-watch asking.** The notes recommend fusing a map that follows another into one pass, for locality and less data movement. Applied here, each refresh worker would ask the write watch about its own copy, inside the parallel refresh. The layer already measured that arrangement: per-range askings took 6,664 kernel calls and 456 ms per frame, because a call that resets written pages costs 30 to 70 µs whatever the range. Merging nearby ranges into one asking per submission reduced the step to 4 to 5 ms per frame. The fixed cost of each kernel call makes the reduce, a single large asking, the better arrangement.

**Communication hiding of the asking.** The triple-buffering note hides communication behind computation when the communication is shorter. The layer implements this as `VICTORY_ASK_FIRST=1`, which starts the submission's asking on its own thread beside the planning that follows. The layer's comment records 4.3 to 5.4 ms of asking against 5.8 to 18.5 ms of planning per frame, so the asking fits inside the planning. The switch is off by default, and its effect on frame time requires a run of the title.

**Stencil over the dirty-page bitmap.** A one-dimensional stencil could close gaps of a few clean pages between dirty runs, giving fewer and longer copies. The refresh code cuts runs at clean pages because shaders may be writing the card copy next to a range; copying a clean page there would overwrite those writes with older title bytes.

**Parallel askings.** The merged runs of one asking cover disjoint ranges and could be asked in parallel. At 30 to 70 µs per call and 4 to 5 ms per frame, a frame holds about a hundred calls, a few per submission, which leaves little to distribute.

## Lessons

The shared counter is a dynamic scheduler, and at these task sizes dynamic scheduling already balances most work. Stealing adds locality and removes contention on the counter, but the contention is small, and the stealing machinery costs more than it saves on passes of tens of microseconds. What the counter cannot fix is a heavy job that arrives late; ordering the work by cost fixes that at the price of one sort.

A policy chosen per task outperforms any fixed policy. The automatic rule follows the same idea as the stencil project's mode selection: measure the shape of the work, then pick the version that suits it.

Where a step consists of system calls with a large fixed cost, batching them into one call matters more than spreading them over threads. The write-watch asking is the clearest case in the layer.

Amdahl's law sets the scale of the gains. The refresh pool is part of a 48 ms serial thread, and the policies change the length of its passes by a few percent to about 30 %.

## Next steps

Three directions follow from these results. A run of the title with `VICTORY_WIDE_STEAL=auto` against the default would show whether real refresh costs are skewed enough for the rule to order them. A run with `VICTORY_ASK_FIRST=1` would show whether hiding the asking behind the planning removes its 4 to 5 ms from the critical thread. The stealing policy and its shares can be removed from the pull request, which would leave only heaviest first and the automatic rule.

## Files and reproduction

- Policies: `crates/victory-gpu/src/steal.rs`; pool integration: `crates/victory-gpu/src/shadow.rs` (`wide_each_scoped_by`); refresh cost: `crates/victory-gpu/src/host.rs`.
- Benchmark: `crates/victory-gpu/src/steal_bench.rs`.
- Sweep script: `experiments/steal/run-steal-bench.ps1`; plots and summaries: `experiments/steal/plot_steal.py`.
- Data, summaries and figures: `experiments/steal/` (first sweep: equal-count and allocating cost shares), `experiments/steal/v2/` (four policies), `experiments/steal/v3/` (counter against the automatic rule).

Build the test binary, then run the sweep and the plots:

```powershell
cargo test --release -p victory-gpu --lib --no-run
powershell -ExecutionPolicy Bypass -File experiments\steal\run-steal-bench.ps1 -Folder experiments\steal\v3 -Modes 'counter,auto'
python experiments\steal\plot_steal.py experiments\steal\v3
```
