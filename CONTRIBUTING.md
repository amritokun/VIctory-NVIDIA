# Contributing

## Review checklist

- Check open pull requests for overlap with the issue and files you are changing.
- Before rebasing, record the old base and head SHAs. After rebasing, use `git range-diff <old-base>..<old-head> <new-base>..<new-head>` to review the changes to the patch series.
- After resolving conflicts, inspect the final diff against `main` and verify that the intended changes from both sides survived.
- Review CI results for the tested merge revision. Report failures and skipped checks in the PR.

## Enabling required checks on `main`

After the four checks pass on `main` and on a PR merge revision, require these GitHub Actions checks in branch protection as proposed in [#1902](https://github.com/trustno1-coder/VIctory-NVIDIA/issues/1902).

- `Windows Release`
- `Windows Diagnostics`
- `Workspace Tests`
- `Clippy`

Enable **Require branches to be up to date before merging**. Require a pull request and one approval from someone other than the author. Dismiss stale approvals when the reviewed diff changes and apply the rules to maintainers as well.

## Evidence by change type

Complete the applicable checks and include the results in the PR.

- [ ] **CI and documentation.** Report the relevant workflow, build, smoke-test or documentation checks.
- [ ] **Performance and frame pacing.** Compare rendered FPS with frame generation off. Record the measurement method, window, run count and significant drops. Report individual run results or a summary with the min–max range for each revision. Report the median and p99 frame times from per-frame samples when available. Mark a claimed gain as inconclusive if it falls within the variation between matched runs.
- [ ] **Startup and pipeline changes.** Verify that the player can take control. Record the time to player control, pipeline backlog, and any crash or device loss. Report cold and warm cache results separately.
- [ ] **Shader and ray tracing changes.** Report DXIL validation and host PSO creation for the affected paths, including cases that failed or were skipped. For BVH builder changes, confirm that the builder dispatches.
- [ ] **Lighting and visual changes.** Compare the same camera view and describe the visible changes in the affected scene.

## GPU testing

For changes to shader lowering, pipeline creation or scheduling, lighting, or ray tracing, a maintainer must review results from a real GPU on the tested revision before approving the PR. Refresh the evidence if a later change affects the tested path.

Record the base and candidate revisions, GPU and driver, wave sizes if relevant, Series X or S profile, rendering settings and cache state.

For each `victory.exe` tested, record its build commit, build profile, SHA-256 and any local build changes. The revision in the `scripts/bench.ps1` summary describes the checkout at the end of the run. Verify which build produced the executable separately.

Choose a scenario relevant to the change. Describe the starting point, the action or route and the end of the test. For each base and candidate comparison, use the same title build and test rig. Match the relevant conditions for that scenario, such as the checkpoint, camera, settings, cache state and measurement window. Record any frame rate cap and identify any setting under test.

Before comparing gameplay FPS, confirm that the player can take control and that the intended scene renders on both revisions. Report any differences in rendering or player control.

Testers can choose their own scenarios. Standing still, running a route and driving are different workloads. Report each workload separately and limit performance claims to the scenarios tested. If you could only run one revision or could not repeat the scenario, report the result as an observation and record the conditions.

For synthetic shader regressions and WARP tests, record the adapter used and any skipped cases. Report these results alongside any real GPU results. Post a sanitised summary in the PR and follow the [asset policy](docs/asset-policy.md). Keep title data, captures and raw logs local.
