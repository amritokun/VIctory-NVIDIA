# VIctory NVIDIA launcher

A window for players who have never used git or a terminal: it gets `victory.exe`, keeps it
up to date, and starts the game with settings picked for the PC. English and Spanish.

## What it does

- **First start**: three steps. Pick `game_scarlett_master.exe`, pick a version, and tick the
  optional downloads (NVIDIA's DLSS files, AMD's FSR 3 files, Microsoft's newer Direct3D 12 on
  Windows 10), which `victory.exe` itself fetches from their makers (`get-dlss`, `get-fsr`,
  `get-d3d12`).
- **Two versions** (Updates):
  - **Stable**: `victory.exe` from the newest GitHub release, its SHA-256 checked against the
    one GitHub gives.
  - **Latest (main)**: the newest `main`, downloaded as a source archive (no git needed) and
    built here with `cargo build --release --locked -p victory`. Rust and Visual Studio's C++
    build tools are installed through winget if missing (one button); rustup fetches the Rust
    version `rust-toolchain.toml` asks for. The build folder is kept, so later updates only
    rebuild what changed.
  - The version before an update is kept and one button puts it back.
- **Play**: `victory.exe play <game> [--preload] [--set …]`, without a console window (DLSS
  Enabler stays off in a process with one, as `scripts\play-foxhound.ps1` notes), its output in
  `%LOCALAPPDATA%\victory\logs\launcher-<time>.log`.
- **What is going on**: the start is followed from its output, at the bottom of the window:
  getting the game ready (a new version's first start prepares the game's code, minutes with
  no window yet), the shader preload, then the game. A start that ends before the game comes
  up says so, with its last lines and the report. Stop ends the start and every process under
  it; closing the launcher before the game is up does the same, so nothing keeps working
  out of sight.
- **Shader preload**: "Preload shaders first" starts with `--preload`. Its progress is read
  as `scripts\preload-window.ps1` reads it (three steps: translating the shaders, making the
  pipelines earlier runs used, storing the ones the game loads at the start), with how far
  each one is and about how long is left. Skip ends the preload, keeping what it made, and the
  game starts, as the window's Skip does. It also shows when `play` preloads by itself (the
  first start of a new `victory.exe` with frame generation on).
- **When the game opens** (Settings): keep the launcher open, hide it until the game closes
  (it comes back by itself, with the session's result), or close it (the game goes on).
- **Profiles**: Performance (Series S), Balanced (Series X, 1080p to 1440p, DLSS Performance)
  and Quality (Series X, 1440p, DLSS Quality); one is suggested from the card's memory and
  the RAM. They are written to `victory-settings.txt`, the file the in-game F1 menu saves, with
  the same `VICTORY_MENU_*` names `play.rs` reads: a change in either shows in both, and every
  other line of that file is kept.
- **Expert mode** (Settings): console, resolution, DLSS mode, frame generation (2x to 4x) and
  its type, frame cap, preload before every start, extra `--set` switches, the exact command
  with a Copy button, MFG Unlocker's download and shader cache clearing.
- **Help**: a report to paste into an issue (PC, version, settings, command, end of the last
  log), the logs folder, and answers to the usual problems.

Everything it keeps is under `%LOCALAPPDATA%\victory\launcher` (or `VICTORY_HOME\launcher`):
`launcher.json`, `stable\` and `main\` with each one's `victory.exe`, and main's source and build.
Nothing is written to the game's folder or to this repository.

## Building

It is not a member of the repository's workspace, so the emulator's build and `Cargo.lock`
do not change. From this folder:

```powershell
cargo build --release
.\target\release\victory-launcher.exe
```

`cargo test` checks the settings file, the switches box, the card detection and that the
pictures draw; `cargo test -- --ignored` also asks GitHub for the newest versions.

## The look

The Vice City sunset and the icon are SVG text in `src/art.rs`, drawn at the start (the
repository takes no image files: `docs/asset-policy.md`). egui cannot blur what is behind a
panel, so the frosted glass is a blurred copy of the background made once at the start, each
panel drawing its own piece of it under a see-through purple.
