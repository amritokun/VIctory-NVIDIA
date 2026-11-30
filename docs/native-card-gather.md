# Native card-step gathers (experimental)

`VICTORY_CARD_GATHER=1` replaces eligible card-step read-side buffer copies
with a native compute helper. It is off by default. The existing card-step
path must already be active (`VICTORY_RELAY=2`, `VICTORY_CARD_STEPS=2` for
buffer copies). This does not change which title data may stay on the GPU.

One dispatch per source gathers disjoint ranges into the existing intermediate
buffer. The original copy-outs and dependency levels remain. A level needs an
average of at least 32 reads per source; too many sources are rejected before
constructing the complete plan. Admission still validates alignment, bounds,
resource capabilities and non-overlapping intermediate destinations. Any
refusal uses the original copies for the whole level, before recording any
gather commands. The immutable jobs upload and source resources stay held
until the recording list's flight has landed.

The per-frame log reports gathered jobs, bytes, dispatches and read-side copy
commands. The latter include work below the threshold or refused for other
reasons; they do not identify density rejection alone.

## Validation and measurements

All fixtures are authored in the tests; no title data is needed. Ordinary
tests skip hardware checks when the host GPU is unavailable:

```powershell
cargo test --locked -p victory-gpu --lib host::card_steps:: -- --test-threads=1
```

With the game closed, the ignored benchmark compares native gathering,
ordinary copies and forced fallback, checks complete payloads, padding and
unchanged sources, then reports alternating median CPU and GPU times:

```powershell
cargo test --release --locked -p victory-gpu --lib native_gather_recording_and_gpu_costs -- --ignored --nocapture --test-threads=1
```

CPU time includes planning and the immutable jobs upload. GPU timestamps
include barriers and one copy-out per job, but exclude submission, fence
waiting and verification readbacks. A separate benchmark measures early
density rejection against the former full collector:

```powershell
cargo test --release --locked -p victory-gpu --lib rejected_prepare_and_accepted_collector_cpu_costs -- --ignored --nocapture --test-threads=1
```

Four idle RTX 3090 measurements on 30 November 2026 saved about 0.40 microseconds
per refused 32-read/two-source preparation and 5.3–12.9 microseconds for the
512-read/64-source cases. Accepted source collection was slightly slower in
three of four repeats, by up to 0.147 microseconds; full accepted preparation
was not measured by that admission benchmark. These are helper measurements,
not gameplay FPS results. Measure the actual admitted/refused workload and
compare the switch on and off in the same scene before enabling it normally.
