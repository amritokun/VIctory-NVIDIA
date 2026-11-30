<!-- Thanks for the pull request. Please label it (pr-fix, pr-feature, pr-performance,
pr-diagnostics, pr-refactor, pr-docs or pr-tests, plus the area labels), or put the label
in the title, like [pr-fix]. -->

Fixes #

## What it changes

<!-- What was wrong, and what this does about it. -->

## Dependencies

- Required PR links and merge order, if applicable

## How it was tested

- Tested revision and commands run, with results and any skipped checks
- Before and after results

### GPU evidence

<!-- Fill in for GPU tests, changes to shader lowering, pipelines, lighting or ray
tracing, or gameplay performance claims. See the applicable checks in CONTRIBUTING.md.
If a real GPU run is pending, say so. Share a sanitised summary and keep title data,
captures and raw logs local. -->

- OS name and version, GPU vendor and model, and driver version
- Adapter and code path actually exercised, including WARP if used, and skipped cases with reasons
- Series X or S profile, resolution, upscaling, frame generation and ray tracing settings
- Wave sizes tested (32 and/or 64 lanes), if relevant, and cache state
- Matched save and scene, and the results for each tested revision

### Performance comparison

<!-- Keep this section for performance claims. Choose a scenario relevant to the
change and repeat it on base and candidate with frame generation off. Use one
table per scenario. List individual results or a summary and min–max for each
revision. Record any frame rate cap and significant drops. Give the source and
method for each metric, including whether FPS comes from periodic samples.
Mark median and p99 frame times as unavailable if you only have periodic
samples. The median in the scripts/bench.ps1 summary table comes from periodic
samples. -->

- Scenario and steps to repeat it (for example, stand at a fixed viewpoint, run a route or drive a route)
- Player control and scene rendering verified on base and candidate

| Metric | Base | Candidate | Measurement conditions |
| --- | --- | --- | --- |
| Executable build commit, profile and SHA-256 | | | |
| Rendered FPS | | | |
| Median frame time (ms) | | | |
| p99 frame time (ms) | | | |
| Gameplay measurement window (s) | | | |
| Number of runs | | | |

## Checked for overlap

- [ ] I searched the open pull requests for the same issue and for the files this touches. Related: #

## Review checklist

<!-- Complete the applicable items and note any follow-up that is still needed. -->

- [ ] After rebasing, I compared the old and new patch series with `git range-diff`.
- [ ] After resolving conflicts, I reviewed the final diff against `main` and verified that the intended changes from both sides survived.
- [ ] I reported the validation results required for this type of change in `CONTRIBUTING.md`.
