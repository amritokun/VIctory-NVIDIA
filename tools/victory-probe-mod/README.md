# victory-probe-mod

A mod DLL for VIctory with two parts:

- a **trainer**: an F4 menu over the game for people, and the same actions
  as commands for scripts;
- **test plans**: automated, unattended test runs the DLL carries out on
  its own.

The full guide, for people, scripts, developers and AI agents, is
[docs/victory-probe-mod.md](../../docs/victory-probe-mod.md).

## What it does

- **Teleports** the player to saved places with the title's own placing
  routine, called on one of its threads. Each teleport runs only when the
  game will take it and is checked afterwards. Each place keeps its camera
  angle, and the camera is turned back to it.
- **Sets and freezes the world clock.** The time of day decides how much an
  8 GB card holds and draws.
- **Knows the game's state**: the player found, spawning, needing a step
  after a load or a respawn, in a vehicle, the window's focus. An action
  that cannot work does not run, and the reason is shown.
- **Runs test plans**: a text file of steps, checked whole before it
  starts. Then:
  - it gets the player out of a vehicle, moves them a step and retries each
    teleport (5 times if not said);
  - it brings the game window back if another takes the front, and keeps
    the game's idle camera away;
  - it takes screenshots before and after each action and at the end of
    each measured stretch;
  - when it gives up or reaches `end`, it closes the game cleanly.
- **`run-plan.ps1`** turns a run into a report: medians of fps, frame time,
  95th percentile, CPU and GPU time, draws and dropped draws, per stretch,
  with the screenshots.
- **`run-bench.ps1`** runs a plan on several variants (other exes, other
  switches), starting and closing the game for each with nobody at the PC,
  and writes a summary with the variants side by side.
- **The menu**: English, Spanish or Portuguese (the game's language by
  default), eight positions, keys taken from the game only while it is
  shown.
- **Watch tools** (`watch`, `guard`): who writes a word of the title's
  memory, with the call stack, from the debug registers. These found the
  offsets.

Nothing of the title is stored: only per-build offsets under our own names,
keyed by the build's BLAKE3 ([docs/asset-policy.md](../../docs/asset-policy.md)).
The Xbox Series master build works out of the box; other builds take a
section in `%LOCALAPPDATA%\victory\probe\mod.cfg`.

## Quick start

```bat
cargo build --release --manifest-path tools/victory-probe-mod/Cargo.toml
copy tools\victory-probe-mod\target\release\victory_probe_mod.dll %LOCALAPPDATA%\victory\mods\
```

1. Start the game with `--set VICTORY_KEYS_FILE=<an empty file>` added to
   the usual options.
2. In the world, press **F4**.
3. To run the example test plan (four places, five measured minutes at
   different hours, screenshots, a report):

   ```bat
   powershell -File tools\victory-probe-mod\run-plan.ps1 -Plan tools\victory-probe-mod\plans\bench-example.txt
   ```

4. The run's screenshots and `report.md` are in
   `%LOCALAPPDATA%\victory\probe\runs\<time>-bench-example\`.

## Checks

```bat
cargo test --release --manifest-path tools/victory-probe-mod/Cargo.toml
cargo clippy --release --all-targets --manifest-path tools/victory-probe-mod/Cargo.toml -- -D warnings
```

This crate stands outside the workspace, so the workspace's `Cargo.lock`
stays as it is; CI does not build it.

By RomanFama592.
