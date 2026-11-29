# VIctory on NVIDIA

An unofficial compatibility layer that runs an Xbox Series title natively on
Windows from files **you** provide. A fork of
[VIctory](https://github.com/Marvisak/VIctory), rebased on
[foxhound](https://github.com/readmet3xt-lab/foxhound), tuned for **NVIDIA RTX**
cards.

> **Usage & Legitimate Software Notice:** By following the build and execution
> steps below, you acknowledge that this compatibility layer is intended solely
> for use with lawfully obtained, user-supplied software that you own and are
> authorized to run. This project does not provide, facilitate, or endorse the
> use of unauthorized copies or proprietary third-party assets.
>
> This project is not affiliated with, endorsed by, or sponsored by the title's
> developer or publisher, Microsoft/Xbox, NVIDIA, or AMD. It contains no game
> files, code, or assets. The software is provided "as is", without warranty of
> any kind. This is not legal advice. See
> [docs/asset-policy.md](docs/asset-policy.md).
>
> **Third-Party Repacks and Unofficial Distributions:** This project has no
> affiliation, partnership, or association with third-party groups or
> individuals that bundle, repackage, or distribute compiled builds of this
> software alongside copyrighted game files, dumps, or unauthorized installers.
> Official releases consist solely of source code and standalone tooling
> distributed through this repository; any pre-packaged bundles distributed
> elsewhere are unauthorized third-party derivatives outside the project's
> control and scope.

**Status:** experimental. Tested on one PC: Windows 11, Ryzen 7 9800X3D, 64 GB
RAM, GeForce RTX 5070 12 GB, Xbox Series build v1.0.2.1. Results vary by card,
driver, and scene.

## What it does

- Reimplements the console's system APIs (high-level emulation) so the title's
  x86-64 code runs natively.
- Translates the title's GPU work and shaders to host Direct3D 12.
- Reads your copy from outside the repository and writes caches and saves under
  `%LOCALAPPDATA%\victory`.
- It does not provide online services, accounts, purchases, telemetry, or tools
  to defeat DRM/anti-cheat, and it contains no game content.

## Requirements

- Windows 10 or 11 (x64), a CPU with AVX2, 32 GB of RAM or more, an SSD, and an
  NVIDIA GeForce RTX card with a recent driver.
- DLSS frame generation: RTX 40 or later (RTX 50 for more than 2x). RTX 20/30
  cards can use AMD FSR 3 frame generation (2x) or the optional MFG Unlocker.
- Your own legally obtained copy of the title's Xbox Series build v1.0.2.1 (the
  folder containing `game_scarlett_master.exe`).
- Windows 10 also needs Microsoft's Direct3D 12 Agility SDK; the first run
  offers to download it. Windows 11 uses its own runtime.
- Optional vendor files are downloaded at runtime from the vendor, not from this
  repository: NVIDIA DLSS/frame generation (~70 MB), AMD FidelityFX/FSR 3
  (~30 MB), and the optional MFG Unlocker (~5 MB).

## How to test compatibility

> ![WARNING](https://img.shields.io/badge/WARNING-LEGALLY%20OBTAINED%20CODE%20ONLY-red?style=for-the-badge)
>
> 🟥 **Legally obtained software only.** *(EL usuario se compromete a ejecutar
> solo código conseguido de forma legítima.)* See the Usage & Legitimate
> Software Notice above.

1. **Use a legally obtained copy.** You must own the title and provide its
   files. This project does not supply, link to, or help obtain them.
2. **Get the build.** Download `victory.exe` from the
   [latest release](https://github.com/trustno1-coder/VIctory-NVIDIA/releases/latest),
   or [build from source](#build-from-source-optional).
3. **Point it at the title.** Put `victory.exe` next to
   `game_scarlett_master.exe`, or pass the folder or executable with `-Exe` /
   `game_dir`.
4. **Run the test.** Double-click `victory.exe` or start the launcher. Windows
   may warn that the publisher is unknown (the file is unsigned): choose
   "More info", then "Run anyway".
5. **Check the result.**
   - [ ] The program starts and reaches its menu.
   - [ ] A scene renders without a black screen or immediate close.
   - [ ] F1 and F3 respond.
   - [ ] The frame generation state matches your card.
   - [ ] The log shows no crash or device loss.
6. **Record evidence.** Keep the logs and, if it crashes, the crash log. Report
   the GPU, Windows version, release, profile, resolution, DLSS mode, and frame
   generation state.

**First run of each build:** the program restarts once after about 20 seconds
while the driver warms up shaders. This is expected, not a crash. It does not
happen again for that build. The first use may also ask to download NVIDIA's
DLSS/frame generation files, and AMD's FSR 3 files when needed; both come from
the vendor, not this repository.

**In the program**

- **F1** opens the settings menu: DLSS, frame generation, frame rate cap,
  console profile, picture size, light estimates, and the main speed switches.
  Arrow keys select and change; Enter applies.
- **F3** opens the stats panel: frame rate and frame time, frames shown with
  frame generation, draws, GPU/submit load, copies, RAM, and VRAM.

Settings, saves, caches, and logs live under `%LOCALAPPDATA%\victory`. Set
`VICTORY_HOME` to move them elsewhere.

## Frame generation support

| Your card | Frame generation | Limits |
| --- | --- | --- |
| GeForce RTX 40 / 50 | **DLSS frame generation** | 2x on RTX 40; more than 2x (up to 6x) needs an RTX 50 |
| GeForce RTX 20 / 30 | **AMD FSR 3 frame generation**, or **DLSS multi frame generation (MFG) through the optional [MFG Unlocker](https://github.com/dashdogy/MFG-Unlocker) mod** | FSR 3: **2x at most**. MFG Unlocker: third-party, not made or supported by NVIDIA or this fork, off by default, and not tested here on RTX 20/30 |
| Other cards (no DLSS) | **AMD FSR 3 frame generation** | **2x at most, Series S profile only**; the title's own upscaler only accepts Series S sizes. Not tested here |

- **F1, FRAME GEN TYPE:** AUTO (DLSS where available, otherwise FSR 3), DLSS,
  or FSR 3. **FRAME GENERATION** turns it on or off.
- **FSR 3** needs AMD's FidelityFX DLLs (`amd_fidelityfx_loader_dx12.dll` and
  `amd_fidelityfx_framegeneration_dx12.dll`, about 30 MB). They are AMD's and
  are not part of this program. The first run offers to download them from
  AMD's GitHub; `victory.exe get-fsr` does it later (`Get-AMD-FSR.cmd` for the
  script launcher). Files are checked against AMD's signature before loading.
- **MFG Unlocker** is a third-party mod. It is off by default. If enabled
  (F1, MFG UNLOCKER, ON, then restart), the next start downloads it from the
  mod's GitHub release and checks the author's SHA-256. NVIDIA does not support
  it, this fork does not support it, and it has not been tested here on RTX
  20/30. Use it at your own risk and check its licence and the vendor's terms.
  FSR 3 (2x) is the supported path on those cards.

## What to expect

On the test PC (RTX 5070 12 GB, 2560x1440, DLSS Quality), the opening rooms
render at mostly 26-30 fps. Frame generation shows 2x to 6x on top of that, by
Streamline's own count. The earlier base ran the same rooms at 15-17 fps.
These are measurements, not guarantees. foxhound's RTX 4070 SUPER numbers are
in [its README](docs/README-foxhound.md).

Known limitations:

- **No ray tracing.** The title's ray tracing is off; an estimate replaces
  indirect light and reflections. Enabling it (`VICTORY_BVH_BUILDER=1` or the
  F1 RAY TRACING option) is slow and visually broken on this base.
- **Frame generation needs GPU memory.** On a full 12 GB card it can report
  memory over budget. Frames are generated only while the program's window has
  focus, and there is about a one-second delay after a change.
- **First run of a new build stutters** while pipelines compile.
- **"SAVE AND RESTART NOW"** can leave the old process running without a
  window; it exits when Windows restarts.
- Other known issues from foxhound (heat-haze pass omitted, hitches in
  cutscenes) also apply.

## Build from source (optional)

You need [Rust](https://rustup.rs) and the
[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
with "Desktop development with C++". In PowerShell:

```powershell
git clone https://github.com/trustno1-coder/VIctory-NVIDIA
cd VIctory-NVIDIA
copy victory.example.toml victory.toml
.\Get-NVIDIA-DLSS.cmd
scripts\play-nvidia.ps1 -Exe 'D:\Games\MyCopy\game_scarlett_master.exe'
```

Set `game_dir` in `victory.toml` to your copy's folder, outside this
repository. The first start builds the layer and takes a few minutes.
`Get-NVIDIA-DLSS.cmd` downloads NVIDIA's files into the git-ignored
`nvidia-sdk\` folder; it is optional for building. `VICTORY_STREAMLINE_DIR`
points to an existing Streamline SDK instead.

Common launcher options: `-FrameGen` / `-FrameGenX 4` (frame generation on),
`-Dlss off`, `dlaa`, `balanced`, or `performance` (upscaler mode), `-Fps 60`
(frame rate cap), `-SeriesS` (1280x720 internal), and `-Build diag`
(diagnostics build).
The F1 menu saves to `victory-settings.txt` and overrides these options at the
next start; delete that file to return to the launcher options. Logs go to
`%LOCALAPPDATA%\victory\logs`, saves to `%LOCALAPPDATA%\victory\data`.

## Reporting a problem

Attach **both** logs from the failing run:

1. **Play log:** `%LOCALAPPDATA%\victory\logs\`, the newest
   `victory-nvidia-play-*.log` (from `victory.exe`) or `victory-nvidia-*.log`
   (from the script launcher). The window shows the path on the `Log: ...` line.
2. **Crash log:** `%LOCALAPPDATA%\VIctory\data\7952987A\crashes.log`, plus the
   newest `*.crash.log` from that run in the `temp` folder there.

Include the GPU, Windows version (10 or 11), release, profile, resolution,
DLSS mode, and frame generation state. Remove personal paths and anything you
do not want public. Never post game content or download links. For a scene that
closes the program, see [docs/windows-memory.md](docs/windows-memory.md).

## Documentation

- [docs/architecture.md](docs/architecture.md): the layer's parts.
- [docs/findings.md](docs/findings.md): measurements behind the choices.
- [docs/dlss.md](docs/dlss.md): DLSS and frame generation.
- [docs/fork-ray-tracing.md](docs/fork-ray-tracing.md): ray tracing and the
  light estimate.
- [docs/windows-memory.md](docs/windows-memory.md): memory troubleshooting.
- [docs/linux-proton.md](docs/linux-proton.md): building on Linux and running
  under Proton (experimental).
- [docs/asset-policy.md](docs/asset-policy.md): what may and may not be in this
  repository.
- [CONTRIBUTING.md](CONTRIBUTING.md), [AGENTS.md](AGENTS.md),
  [docs/COMPLIANCE.md](docs/COMPLIANCE.md),
  [docs/INTEROPERABILITY.md](docs/INTEROPERABILITY.md): contribution and scope
  rules.

## Credits

This fork builds on other people's work; the history is kept.

- [foxhound](https://github.com/readmet3xt-lab/foxhound) by readmet3xt-lab: the
  base since 2026-11-26.
- [VIctory](https://github.com/Marvisak/VIctory) by Marvisak and contributors:
  loader, runtime services, Direct3D 12 backend, and shader recompiler.
- [fxceless/victory-fork](https://github.com/fxceless/victory-fork),
  [avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX),
  [codec-d/cool_fox](https://github.com/codec-d/cool_fox),
  [DexNom/VIctory](https://github.com/DexNom/VIctory), and
  [Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD):
  earlier work carried into the history.
- Everyone who sent pull requests before the move, and DueTonight and
  mikan123pro for testing save sharing in
  [discussion #520](https://github.com/trustno1-coder/VIctory-NVIDIA/discussions/520).
- NVIDIA Streamline, DLSS, and Reflex are NVIDIA's; they are loaded at runtime
  from a folder you supply.
- Much of this fork's code was written with
  [Claude Code](https://claude.com/claude-code).

## License

GPL-3.0-or-later, as VIctory and foxhound. See [LICENSE](LICENSE). The one file
not covered is named in [docs/asset-policy.md](docs/asset-policy.md).
