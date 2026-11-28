# Launcher: `VICTORY_HELPER_PRIORITY=on`, so list translators stay at normal priority

## Problem

The launcher sets `VICTORY_HELPER_PRIORITY=1` by default (`apps/victory/src/play.rs:77` on 8fc2254).
The layer reads the variable in two ways:

- `cores::helper_priority` (`crates/victory-gpu/src/cores.rs:79`) parses it as a number. `cores::ask`
  (`cores.rs:88-90`) then gives that thread priority to **every** thread that goes through
  `keep_*_on_fast_cores`, before the `VICTORY_FAST_CORES` stage check (`cores.rs:93`). That includes the
  eight threads that translate lists (`list/thin.rs:306`), the `victory-under` pool, the relay and the
  late-wait thread.
- `cores::helpers_raised` (`cores.rs:130`) reads it as an on/off switch, on unless `0`. It raises only
  the helpers the submitting thread waits for: `shadow::wide`, the `land` pools, the heaps' records,
  and the pass over the heap's views.

With `1`, the eight translators run above normal, level with the submitting thread (`victory-submit`,
above normal since `queue::behind`). The scheduler then rotates the submitting thread with them. The
`helpers_raised` doc wants the opposite: helpers "ahead of the title's threads and of the threads that
translate lists". It was measured that way on a 6-core / 12-thread i5-12400F with `VICTORY_AB` (run10,
Series S at 540p, medians of 5-second windows in the world, off / on):

- 8.6 / 9.6 fps
- refreshes 23.1 / 17.6 ms a frame
- waiting for the heaps' records 6.2 / 2.5 ms
- the card idle behind the submitting thread 24.7 / 13.2 ms

In a play log on a Ryzen 5 9600X (6 cores / 12 threads, Series S, texture pool off), the translators
used 160-315 ms of CPU per frame. The submitting thread worked 43-77 ms per frame, and the title's
threads waited 3-7 ms per frame for it at presents.

## Change

The launcher's default becomes `VICTORY_HELPER_PRIORITY=on` (`play.rs:79`). The value is not a number,
so `helper_priority` returns `None` and `ask` leaves priorities alone. It is not `0`, so `helpers_raised`
stays on. Result: helpers above normal, the submitting thread above normal by its own call, the
translators at normal.

The meaning of numeric values in `cores.rs` is unchanged. A value the user gives (`--set`, or the
settings file) still wins over the launcher's.

Side effect to watch: the relay and late-wait threads also stay at normal. They got above normal only
through the numeric value, and `helpers_raised`'s list does not name them.

## Tests

- `a_plain_start_is_the_launchers` checks every launcher default, `"on"` included.
- `options_and_set_are_applied` now also checks that `--set VICTORY_HELPER_PRIORITY=1` wins over the
  default.
- `cargo test -p victory -p victory-gpu --lib`, `cargo build --release --locked --bin victory`.

## To be measured on a Ryzen 5 9600X

Same route, before (`--set VICTORY_HELPER_PRIORITY=1`) and after (the new default):

- fps median and submitting-thread ms/frame (`scripts/bench.py`)
- the `VICTORY_ASYNC_SUBMIT` line's wait at presents
- the relay's landing time
