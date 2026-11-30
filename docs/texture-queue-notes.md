# Combined 8 GB build and texture queue notes

This branch builds on the combined 8 GB, render and texture patches. It adds
the queue posting portion of [PR #3476](https://github.com/trustno1-coder/VIctory-NVIDIA/pull/3476).
Descriptor updates can be posted when the texture queue lock is busy. The
lock holder applies the pending updates, with per-slot checks to protect
newer writes. The queue log reports posted, deferred and applied updates.

## Compare in gameplay

Build with `cargo build --release --locked -p victory`. Start with queue
posting enabled. Set `VICTORY_QUEUE_POST=0` for the control run with the
same executable. Use the same save, intensive scene, camera route, settings
and cache conditions. Compare the texture queue's combined wait time per
five seconds, median and 95th-percentile frame times, and the number and
appearance of waiting textures. Exclude menus and loading transitions.

An earlier in-world run recorded roughly 90,000 queue-lock acquisitions
and 1,500 ms of combined thread wait in one five-second interval. Around
1,280 ms came from recording texture slots. These are baseline observations.
The effect on gameplay frame times and texture appearance on the target
8 GB system remains unmeasured.

## Validation

- Windows release build passed.
- PowerShell launcher and archive preflight passed with queue posting on and off.
- Descriptor tests and the targeted posted-update race test passed.
  Across those runs, 76 passed and one was ignored.
