# Performance log analyzer

Run with Python 3.8 or newer. By default the report goes to stdout.

```powershell
python -I scripts/perf_analyzer.py baseline.log
python -I scripts/perf_analyzer.py baseline.log candidate.log --comparable --output $env:TEMP\victory-report.md
python -I -B -m unittest discover -s scripts -p test_perf_analyzer.py
```

Use `--comparable` for captures with the same workload and measurement interval,
hardware, driver, render settings, frame generation, and diagnostics flags.
Trim startup and mismatched portions before comparing. Log formats lack enough
metadata to verify these conditions automatically. Without confirmation both
summaries are still printed.

Reports derived from real logs may contain proprietary context. The CLI refuses
to write them anywhere inside the VIctory source tree. Write reports to a
temporary directory or another location outside the repository.

The frame meter in `crates/victory-gpu/src/host.rs` reports presented FPS,
elapsed wall time per frame, CPU preparation, and CPU time waiting for the
GPU. Submitting thread work comes from a separate counter. The timestamp line
in `crates/victory-gpu/src/host/spans.rs` estimates GPU execution within
measured submission brackets. It divides completed, older samples by the
current window's frame count, excludes some helper work, and suits steady
scenes. Windows with no confirmed submissions or reported skipped samples
are omitted. CPU and GPU times can overlap.

Summary means weight each reported window equally. The median, p95 and p99 in
the table come directly from each window's present intervals. No pooled
percentiles or individual frame intervals can be recovered from these lines.
Missing fields appear as unavailable. Detectably malformed records are counted
and skipped, and a usable frame meter can survive a truncated timing suffix.

A comparison requires three windows per metric in each run and checks timing
coverage against the available frame meter where applicable. Flags indicate
worsening at or above `--regression` percent (default 5). They are descriptive
and do not establish causation or statistical significance.

Exit status 0 means the report was generated, including when data is missing,
comparison is skipped, or a threshold flag appears. Invalid arguments and
file I/O errors return 2. Fixtures contain original synthetic text only.
