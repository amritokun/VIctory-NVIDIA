# Conditional 33.33 ms frame budget

Use an ordered dependency graph. For each frame, count CPU service along submission production and GPU service on each occupied engine. Copies/helpers count once as associated intervals. A wait contributed by a producer already counted is an edge, not a second duration. Track uncovered starvation and present backpressure separately. As a coarse steady-state lower bound, period is at least max(CPU feed interval, GPU critical service), and gets larger with non-overlapping bubbles and pacing. Input-to-display latency can sum across stages while throughput overlaps them.

Historical illustrative base: CPU 50 ms and dominant GPU path 48 ms. Reported ~41 ms title-attributed and 8.6–12 ms helpers do not reconcile exactly to 48 ms. Capture provenance and overlap are unknown. For sensitivity only, use a partition of 39 ms title-attributed critical work and 9 ms helper critical work including transfers. This is an assumed partition, not a revised historical measurement.

| Scenario | CPU feed target and reduction | GPU critical target and reduction | Conditional ceiling and premise |
| --- | --- | --- | --- |
| Conservative | 45–47 ms, −3 to −5 | 44–46 ms, −2 to −4, helpers/transfer | ~21–22 fps at zero additional bubbles. Medium-low confidence. Existing clean-range/pack/placement improvements yield net savings after CPU overhead. CPU remains near GPU. |
| Intermediate | 36–40 ms, −10 to −14 | 37–41 ms, −7 to −11, roughly 4–5 helper plus 3–6 title/dependency | ~24–27 fps. Low confidence. Needs high hit rates, less artificial synchronization and stable residency. CPU and GPU still alternate. |
| Structural | 29–32 ms, −18 to −21 | 29–32 ms, −16 to −19, roughly 5–7 helper plus 11–12 title/dependency | ~31–34 fps with zero bubbles. Very low confidence. Requires interval ownership, materially less title-attributed execution or idle, and slow mode mitigation. |

A target point is 31 ms CPU feed, overlapped with 26 ms title GPU and 5 ms helpers including transfer. At most 2.33 ms remains for uncovered bubbles/pacing. Prove this envelope in normal and driving scenes with matched profiles. At a genuine serial title cost of 41 ms, removing helpers alone caps ~24.4 fps. At 48 ms current-equivalent GPU service, 14.67 ms must disappear even with zero added bubbles. Slow mode does not fit any scenario until reduced separately. No combination in this table is supported as a measured outcome.
