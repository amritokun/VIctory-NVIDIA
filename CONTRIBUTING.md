# Contributing

## Review checklist

- Check open pull requests for overlap with the issue and files you are changing.
- Link any PR this change depends on for build, test or runtime behaviour and state the required merge order. PR CI tests one merge revision per run. If you validate before the prerequisites land, test the combined changes in the stated order and report the base SHA, each PR head SHA and the results. After the prerequisites land, update the PR branch against `main` and review CI for the new merge revision.
- Before rebasing, record the old base and head SHAs. After rebasing, use `git range-diff <old-base>..<old-head> <new-base>..<new-head>` to review the changes to the patch series.
- After resolving conflicts, inspect the final diff against `main` and verify that the intended changes from both sides survived.
- For open PRs targeting `main`, automation adds `needs-rebase` when GitHub confirms a merge conflict with `main` and removes it when GitHub confirms the conflict is resolved. Checks run when a PR opens, reopens, changes head or changes base, and hourly to catch changes to `main`. Large sweeps defer excess label updates to the next run. Windows Integration reports conflicts between PRs in the preparation job log.
- Review CI results for the tested merge revision. Report failures and skipped checks in the PR.

## Manual integration builds

Once the workflow is on the default branch, open **Actions → Windows Integration → Run workflow** and select `main`. Enter up to 10 distinct PR numbers in merge order, separated by commas or spaces. Each PR must be open and target `main`. You can also dispatch the build from the command line.

```sh
gh workflow run integration.yml --repo trustno1-coder/VIctory-NVIDIA --ref main --field 'prs=123 456'
```

Preparation uses the `main` commit recorded at dispatch and snapshots the PR heads. It fails if a fetched head differs from its snapshot or a merge conflicts. All four CI checks use the same combined revision.

Use the run summary for the exact base, ordered PR heads and tested combined SHA. A rerun that repeats preparation resolves the PR heads again, so verify the SHAs in that attempt. If the release artifact is available, its manifest identifies the tested executable.

Link the run in the PR and record the tested combined SHA and PR numbers in merge order. Once the prerequisites land, update the dependent branch against `main` and review its ordinary PR checks on the new merge revision.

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

Record the base and candidate revisions, OS name and version, GPU vendor and model, driver version, wave sizes if relevant, Series X or S profile, rendering settings and cache state. For each test, report the adapter and code path actually exercised, including WARP if used, and any skipped cases with reasons.

For each `victory.exe` tested, record its build commit, build profile, SHA-256 and any local build changes. Use the accompanying `build-info.txt` for CI release builds. The revision in the `scripts/bench.ps1` summary describes the checkout at the end of the run. Verify which build produced the executable separately.

Choose a scenario relevant to the change. Describe the starting point, the action or route and the end of the test. For each base and candidate comparison, use the same title build and test rig. Match the relevant conditions for that scenario, such as the checkpoint, camera, settings, cache state and measurement window. Record any frame rate cap and identify any setting under test.

Before comparing gameplay FPS, confirm that the player can take control and that the intended scene renders on both revisions. Report any differences in rendering or player control.

Testers can choose their own scenarios. Standing still, running a route and driving are different workloads. Report each workload separately and limit performance claims to the scenarios tested. If you could only run one revision or could not repeat the scenario, report the result as an observation and record the conditions.

Report synthetic shader regression and WARP test results alongside any real GPU results. Post a sanitised summary in the PR and follow the [asset policy](docs/asset-policy.md). Keep title data, captures and raw logs local.
