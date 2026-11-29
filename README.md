# VIctory on NVIDIA

VIctory on NVIDIA is a fork of [VIctory](https://github.com/Marvisak/VIctory)
based on [foxhound](https://github.com/readmet3xt-lab/foxhound). It runs an
Xbox Series title on Windows using files you supply and is tuned for NVIDIA
RTX cards.

The repository and releases contain no game files. For a title launch, use
your own legally obtained Xbox Series v1.0.2.1 dump and keep it outside the
checkout. VIctory is unaffiliated with the title's developer or publisher
and with NVIDIA. [Asset policy](docs/asset-policy.md)

## Getting started

### Quick Start

1. Use Windows 10 or 11 x64, an AVX2-capable CPU, an SSD, at least 32 GB of
   RAM, and an NVIDIA GeForce RTX card with a current driver. The GPU and
   driver need Direct3D 12 Shader Model 6.6, directly indexed descriptor
   heaps, and mesh shader support for parts of the world.
2. Download the Windows executable from the
   [latest release](https://github.com/trustno1-coder/VIctory-NVIDIA/releases/latest).
   Place the standalone `victory.exe` beside `game_scarlett_master.exe` in your
   authorized dump and double-click `victory.exe`.
3. Follow the startup prompts for optional graphics components. On Windows
   10, accept the Direct3D 12 Agility SDK prompt if the launcher reports it
   is needed. Check the startup log to see which graphics features loaded.

Use **F1** for settings and **F3** for performance and memory counters. The
standalone launcher stores settings, caches, saves and play logs under
`%LOCALAPPDATA%\victory` by default. To move that root for a launch, set
`$env:VICTORY_HOME = 'D:\victory'` in PowerShell before starting the standalone
executable from that window. The Agility SDK lives beside the executable
under `D3D12\`.

### In-game controls and GPU selection

**Choosing a GPU on a PC with more than one**

If VIctory picks a different GPU than you intended, open PowerShell in the
folder containing `victory.exe`. Set `VICTORY_ADAPTER` and launch from the same
window.

```powershell
$env:VICTORY_ADAPTER = 'RTX 5070 Ti'
.\victory.exe
```

Replace `RTX 5070 Ti` with a distinctive part of your GPU's name. VIctory
uses the first hardware adapter whose name contains that text, ignoring case.
If no name matches, it uses its default selection. Check the `adapter` field
on the `host device on the card` line in the play log to see which GPU it chose.

**In the game**

In F1, **CONTROLS** selects Auto, Keyboard, Gamepad, or DualSense (Native). Save and restart to apply it. Auto keeps the mixed input behavior. Keyboard uses keyboard gamepad emulation. Mouse capture remains a separate setting for Auto and Keyboard. Gamepad accepts XInput and uses native Sony HID when XInput is unavailable. DualSense (Native) reads the original DualSense and DualSense Edge over USB or Bluetooth, even if a virtual XInput pad is present.

- **F1** brings up the settings menu (arrow keys pick and change, Enter does
  it): DLSS, frame generation, frame rate cap, `VEHICLE AUTO-CENTER`, and more.
- For controller navigation in F1, set `VICTORY_MENU_PAD=menu` before
  launch. Open F1 with the keyboard or a spare controller button mapped
  to F1 in your input software. On the physical pad in slot 0, D-pad
  up/down picks a row, left/right changes its value, A (Cross) activates it
  and B (Circle) goes back. Select **STATS PANEL (F3)** to toggle F3.
- To also open or close F1 with L3+R3, use `VICTORY_MENU_PAD=1`. Press the
  two sticks within 250 ms of each other while they overlap. Release both
  to rearm. When the game uses that pad, both clicks reach it on their original samples,
  so this shortcut can also trigger a game binding. Use `menu` with a
  dedicated F1 binding if the game uses that combination.
- Controller navigation is off by default. It takes only fresh navigation
  presses while F1 is open, focused and has no controller toggle pending.
  A consumed press stays held back until release or focus loss. In the
  background the full pad passes through. Other controller slots, analog
  sticks and triggers pass through.
- In mouse and keyboard mode, the menu can still read the slot-zero XInput
  pad while the game keeps its keyboard and mouse input. In **Key Bindings**,
  select a row with A, then press the keyboard key or mouse button to assign.
  B cancels a pending assignment or returns to Settings.
- **F3** shows the stats panel (frame rate, frame generation, draws, GPU and
  memory numbers).
- **Pads**: Xbox (XInput) pads, PlayStation 4 and 5 pads, and generic HID
  pads (DirectInput pads), such as the no-name USB pads sold as "PC
  Controller" or "USB Gamepad" (tested with a DragonRise "PC Controller",
  0079:0126). An Xbox pad, while one is connected, is read instead of them.
  Generic pads do not rumble. Their buttons follow the PlayStation
  look-alike layout (Logitech and Nintendo pads get those makers' usual
  numbering, not tested here). A flight stick or a wheel is read as a pad
  too; if one moves the camera by itself, turn generic pads off (below). If
  yours comes out wrong, run `victory.exe pads` in a command prompt and
  press each button: it shows the number each one sends. Then add a line
  `VICTORY_PAD_BUTTONS=` to `%LOCALAPPDATA%\victory\victory-settings.txt`,
  with the numbers for A,B,X,Y,LB,RB,LT,RT,View,Menu,LS,RS (A is the bottom
  button). The default is `VICTORY_PAD_BUTTONS=3,2,4,1,5,6,7,8,9,10,11,12`.
  `VICTORY_GENERIC_PADS=0` turns generic pads off (`VICTORY_DUALSENSE=0`
  turns off only the PlayStation pads).
- **F8** toggles vehicle camera auto-center bypass live (bypassed by default;
  `VICTORY_VEHICLE_AUTO_CENTER=1` or **F1 > VEHICLE AUTO-CENTER** re-enables it).
- **F9** manually toggles mouse cursor capture; **`[`** / **`]`** step mouse
  sensitivity down/up by 15%.
- **Native 1:1 mouse aiming & keyboard controls** (`VICTORY_NATIVE_MOUSE=1` by
  default; `=0` falls back to `VICTORY_MOUSE_CAPTURE`):
  - **Camera & menus**: raw mouse deltas drive 1:1 camera radians with native
    ADS/zoom scaling, and automatically release/restore the cursor on the Pause
    menu, Map, Shop/Modal UI, and the **F1** overlay (click back in to re-lock
    without firing).
  - **On foot / aircraft**: `WASD` move/pitch, `LMB` = RT (fire), `RMB` = LT
    (aim), `MMB` / `H` / `Ctrl` = R3, `Shift` / `F` = L3, `Space` / `Enter` = A,
    `R` / `Backspace` = B, `X` / `Y`, `Q` = LB, `E` = RB, `Esc` = Menu,
    `Tab` = View, Arrow keys = D-pad (when no controller is attached, `IJKL` and
    `Z`/`C` also drive the stand-in right stick and triggers).
  - **Radial wheel (`Q`)**: moving the mouse selects sectors; scrolling the
    mouse wheel cycles sub-slot items via `RT` / `LT` (`VICTORY_WHEEL_SCROLL_INVERT=1`
    inverts wheel direction).
  - **Driving (non-aircraft vehicles)**: `W` = RT (throttle), `S` = LT
    (brake/reverse), `A`/`D` steer, `LShift`/`LCtrl` pitch forward/back
    (bikes/boats), `Space` = A, `E` = RB (handbrake), `F` = L3 (horn), `MMB` = R3
    (look behind), and when the radial wheel is closed `RMB` = LB / `LMB` = RB.
  - **Tuning env vars**: `VICTORY_MOUSE_SENS` (default `0.0015`),
    `VICTORY_MOUSE_INVERT_Y=1`, `VICTORY_WHEEL_SENS` (default `0.008`),
    `VICTORY_WHEEL_SCROLL_INVERT=1`, `VICTORY_VEHICLE_AUTO_CENTER=1`,
    `VICTORY_NATIVE_MOUSE=0`. With native aiming disabled, the existing
    **F1 > MOUSE AND KEYBOARD** mode uses the custom keys and sensitivity in
    `bindings.ini`.

### Build from source

Install Git, [Rust through rustup](https://rustup.rs), and
[Visual Studio Build Tools](https://visualstudio.microsoft.com/visual-cpp-build-tools/)
with **Desktop development with C++**, the x64 MSVC compiler and linker, and
a Windows SDK. Use a Windows x64 PowerShell session. Rustup reads
[`rust-toolchain.toml`](rust-toolchain.toml) in the checkout, which pins
Rust **1.98.1** with the `x86_64-pc-windows-msvc` target. The first build
needs access to Cargo dependencies unless they are already cached.

```powershell
git clone https://github.com/trustno1-coder/VIctory-NVIDIA.git
Set-Location VIctory-NVIDIA
cargo build --release --locked -p victory
```

This produces `target\release\victory.exe` with Cargo's default output
directory. Keep Cargo's default output directory when using the checkout
launcher, which looks for the executable there. Game files, Streamline and
FidelityFX are runtime inputs and are unnecessary for compilation.

### Launch from the checkout

Run the following from the repository root in a normal PowerShell window.
Replace the example path with the absolute path to your authorized executable.

```powershell
powershell -ExecutionPolicy Bypass -File .\scripts\play-nvidia.ps1 -Exe 'D:\Games\MyDump\game_scarlett_master.exe'
```

The execution policy applies to the child PowerShell process. The script
forwards its arguments to `play-foxhound.ps1`, which builds the release
executable if it is missing. Rerun the Cargo build after changing source
to refresh an existing executable. `-Exe` is required even when a
`victory.toml` file or `VICTORY_GAME_DIR` is set.

With fresh settings the script selects Series X at 2560×1440, requests
DLSS Quality when Streamline is available, and leaves frame generation off.
The script reads `victory-settings.txt` under `VICTORY_HOME` when set, or in the repository root. Saved F1
selections can override the options below. Move the settings file aside
for a run with fresh settings.

| Option | Effect |
| --- | --- |
| `-SeriesS` | Selects the Series S profile with a 1280×720 internal resolution. |
| `-Res 1440`, `1080to1440` or `4k` | Selects the Series X resolution. |
| `-Dlss off`, `dlaa`, `quality`, `balanced`, `performance` or `ultraperformance` | Selects the upscaler mode. |
| `-Fps 60` | Caps the render rate at 60 FPS. |
| `-FrameGen -FrameGenX 4` | Requests 4× frame generation at startup, subject to driver and hardware support. |
| `-FrameGenReady` | Prepares frame generation for toggling in F1 while initially leaving it off. |
| `-Preload` | Prepares shaders and previously recorded pipelines before launch. |
| `-FgType auto`, `dlss` or `fsr` | Selects the frame-generation backend. |

Some checkouts also include `Play-VIctory.cmd`. It uses `VICTORY_GAME_DIR`
to locate the title and applies a separate Series S preset. It expects a
prebuilt executable. The options above belong to `play-nvidia.ps1`.

### Optional graphics dependencies

| Component | When to use it | Setup |
| --- | --- | --- |
| NVIDIA Streamline | DLSS Super Resolution or DLSS Frame Generation | Accept the standalone launcher's startup prompt, or run `.\Get-NVIDIA-DLSS.cmd` for the checkout launcher. The script looks in `nvidia-sdk\Streamline\bin\x64` or the directory set in `VICTORY_STREAMLINE_DIR`. |
| AMD FidelityFX | FSR 3 frame generation | Use `.\victory.exe get-fsr` beside the standalone executable or `.\Get-AMD-FSR.cmd` from the checkout root. The script looks in `amd-sdk\FidelityFX\bin` or `VICTORY_FIDELITYFX_DIR`. |
| Microsoft D3D12 Agility SDK | Windows 10 for the translated shaders and their root signatures | Use `.\victory.exe get-d3d12` beside the executable, or run `.\Get-D3D12.cmd` from the source checkout for a release build. |

These files come from their respective vendors under their own licenses.
DLSS Frame Generation requires an RTX 40 or 50 series GPU and
hardware-accelerated GPU scheduling. Multipliers above 2× require an RTX 50
series GPU and depend on driver support. FSR 3 frame generation is capped
at 2×. Use Series S for FSR 3 with the title's upscaler when DLSS is unavailable.
The startup notice and log show what actually initialized.

- <a id="mfg-unlocker"></a>**RTX 20 and 30 cards: DLSS multi frame generation
  (MFG) works through the [MFG Unlocker](https://github.com/dashdogy/MFG-Unlocker)
  mod.** The fork supports loading it, but the mod is someone else's: it is not
  made or supported by NVIDIA (whose DLSS frame generation is for RTX 40 and
  later) or by this fork, and we have not tested it on an RTX 20 or 30
  ourselves. It is an option, off by default: **F1, MFG UNLOCKER, ON**, then
  restart. On, the next start
  downloads it by itself from the mod's own GitHub release (v1.7.2, about 5 MB,
  checked against the SHA-256 its author published) into
  `%LOCALAPPDATA%\victory\mfg-unlocker`, and every start loads it. Nothing is
  renamed or copied. The script launcher loads it too
  (`scripts\play-foxhound.ps1`, and Steam through it): before, only
  `victory play` did, so a start from the script carried the switch and no mod.
  What it unlocks is DLSS frame generation, so **DLSS has to be on and FRAME
  GENERATION at 2X or more**; with frame generation off, or FSR 3 picked, the
  mod is left out rather than loaded for nothing, and the start says so.
  Generated frames appear only in the game itself, with its window focused —
  not on the title screen or while loading. The start's notice then reads
  `FRAME GEN: DLSS, UNLOCKED BY A MOD`. On an RTX 20 or 30 the first start also asks once (No unless
  you type y). `victory.exe get-mfg` downloads it by hand. The mod writes its own
  `RTXMFG-...` logs and settings beside `victory.exe`, and Backspace opens its
  menu. The start's notice says "UNLOCKED BY A MOD" and the log says it was
  loaded. If the game crashes or frame generation fails, turn it off in F1 (or
  add `VICTORY_MFG_UNLOCKER=` to `%LOCALAPPDATA%\victory\victory-settings.txt`).
  FSR 3 frame generation (2x) is the fully supported way on those cards. A
  `winmm.dll` copy of the mod beside `victory.exe` still works too.
- RTX 20 and 30 cards can also run
  [DLSS Enabler](https://www.nexusmods.com/site/mods/757) (not ours either;
  tried on an RTX 2080 with the script launcher): frame generation from 2x to
  6x by Streamline's count. It takes four steps of set-up and has known faults,
  in [docs/dlss.md](docs/dlss.md#rtx-20-and-30-cards-dlss-enabler-a-mod-not-ours).

### Other launcher options

`Play-MyRig.cmd` (`scripts\play-rig.ps1`) is a wrapper around `victory.exe play`
that checks the PC first (commit room, a game process left behind, fast and slow
cores, the card's memory) and picks the settings for it. Its `-Summary` turns a
run's log into frame rate, stalls and memory numbers, so settings can be compared.
See [docs/rig-launcher.md](docs/rig-launcher.md).

**Starting it through Steam (controller support)**

Steam's *Add a Non-Steam Game* browser lists `.exe` files only, so
`play-foxhound.ps1` cannot be picked there — and a game started outside Steam
gets neither Steam's overlay nor Steam Input, which is what a Stadia controller
needs (over Bluetooth it is a generic HID pad, not XInput, and Steam Input is
what turns it into the virtual Xbox pad the title reads).

`scripts\play-foxhound.exe` is that script as a program Steam takes: it starts
Windows PowerShell with `play-foxhound.ps1` beside it and hands every argument
on, so the launch options are the script's own.

1. Build it once (Rust is needed for this repository anyway):

   ```powershell
   scripts\build-steam-launcher.cmd
   ```

2. Steam, **Games → Add a Non-Steam Game → Browse** → the
   `scripts\play-foxhound.exe` that step 1 built, then **Add Selected
   Programs**. Rename it if you like (right-click, Properties).

3. Right-click it, **Properties → Launch Options**, and put the path of **your
   own** `game_scarlett_master.exe` there — nothing else:

   ```
   "D:\Games\MyDump\game_scarlett_master.exe"
   ```

   A first argument that is not a switch is taken as the title and gets `-Exe`
   in front of it; the script's options work as well, e.g.
   `"D:\Games\MyDump\game_scarlett_master.exe" -FrameGen -Dlss balanced`.
   Or write the same lines into `scripts\play-args.txt` (one argument a line,
   `#` for comments) and leave the launch options empty.

   Switches the script takes through `-More` work here too, as `NAME=VALUE`
   (a hashtable cannot be written on a command line): several of them
   comma-separated, in one argument —
   `-More VICTORY_GAMEPAD_LOG=1,VICTORY_AMBIENT=0.8`. `NAME=` unsets a switch.

4. Controllers: Steam, **Settings → Controller** — turn on **Steam Input for
   Xbox/PlayStation controllers** and **Generic Gamepad Configuration Support**
   (a Stadia controller is a generic pad, so that second one is what makes
   Steam Input answer for it). Start the game from Steam and, in its controller
   settings, pick a gamepad template.

   The game has to be started from Steam for this: Steam Input only reaches a
   game Steam itself started. Pair the controller first (Stadia: hold
   **Stadia** + **Y** until the light flashes; Windows, Settings, Bluetooth),
   and check under Settings → Controller that Steam lists it.

   If nothing answers in the game, start it once with
   `... -More VICTORY_GAMEPAD_LOG=1`: the log
   (`%LOCALAPPDATA%\victory\logs`, the file the console names on its `Log:`
   line) then says, per pad slot, which XInput path answered and what the pad
   sent, or that no pad answered it at all.

   **F1's MOUSE AND KEYBOARD (`VICTORY_MNK=1`) turns the pad reader off
   altogether** — the mouse and the keyboard stand in for the pad instead, and
   then neither the Stadia controller nor Steam Input's virtual pad is read.
   For a controller, switch MOUSE AND KEYBOARD off in F1 (the console line
   `mouse/keyboard on: ...` at the start says when it is on).

- The whole chain is what Steam started (its PowerShell, the script,
  `victory.exe`, the title), so Steam counts the game as running and keeps its
  overlay and Steam Input on it until the game window closes.
- The F1 menu's saved settings stay where the script keeps them
  (`victory-settings.txt` in this folder), because this runs the same script.
- **Release download instead:** if `victory.exe` sits in your dump's folder, add
  *that* to Steam with no launch options — started with no arguments it plays
  the title beside it. Its switches are the built-in launcher's own, though,
  and its F1 menu saves to `%LOCALAPPDATA%\victory\victory-settings.txt`.

Options, requirements in full and the details are under
[How to run it](#how-to-run-it).

### Troubleshooting

- **Build fails.** Run `rustc --version` and `cargo --version` from the
  checkout. If `link.exe`, `delayimp.lib` or Windows SDK libraries are
  missing, check the x64 MSVC tools and Windows SDK components in Visual
  Studio Installer. Reopen PowerShell or use Developer PowerShell for
  Visual Studio, then rerun the locked build. Read the first Cargo error
  for dependency download or toolchain installation failures.
- **Black screen or early exit.** Check the play log for Shader Model 6.6
  or D3D12 initialization errors. On Windows 10, check that
  `D3D12\D3D12Core.dll` is beside the executable you actually ran. If the
  menu or audio works but the scene is black, check the log for pending
  pipelines or a blocked texture queue and retry with frame generation off.
- **DLSS or FSR is missing.** Check the startup notice and verify the
  vendor DLL directory for the launcher you used. The PowerShell launcher
  checks for `sl.interposer.dll` before enabling DLSS. Use `-Dlss off`
  to test the title's upscaler and check the F1 settings for overrides.
- **Out of memory during scene loading.** Check Task Manager's **Committed**
  value under **Performance > Memory** and the dedicated and shared GPU
  memory counters. If the system is near its commit limit, check whether
  Windows has a system-managed page file and free space for it. Close
  unused applications and try Series S with frame generation off. On
  integrated GPUs, shared GPU memory also consumes system RAM.
  [Windows memory troubleshooting](docs/windows-memory.md)

For a problem report, include the GPU, Windows version, release or source
revision, and launch method. Attach the play log printed on the `Log:`
line and any matching crash log. The checkout launcher writes
`victory-nvidia-*.log` under `%LOCALAPPDATA%\victory\logs` by default, or under
`VICTORY_HOME\logs` when set. For the standalone
launcher, check the `logs` directory under its configured root for
`victory-nvidia-play-*.log`. Run `victory.exe config` to locate the active data directory. With the default
data directory, check
`%LOCALAPPDATA%\VIctory\data\7952987A\crashes.log` and the newest matching
`*.crash.log` under that title directory's `temp\` folder. Share only logs
that comply with the [asset policy](docs/asset-policy.md).

## Developer regression testing

Run synthetic regressions from the repository root in a fresh PowerShell
session without title paths or experimental runtime overrides. Use the
repository's generated fixtures. Some GPU tests need a working Direct3D 12
adapter, and tests that require external inputs can skip when those inputs
are absent. Leave ignored tests opt-in and check their prerequisites before
running them individually.

```powershell
cargo test --locked --release -p victory-shader
cargo test --locked --release -p victory-gpu --lib
cargo test --locked --workspace --release --no-fail-fast
```

For an authorized workload that needs separate writable paths, set the
following variables for the current PowerShell session. Keep all workload
inputs and generated output outside the checkout, and keep persistent data
outside the disposable cache.

```powershell
$env:VICTORY_CACHE_DIR = 'D:\victory-test\cache'
$env:VICTORY_DATA_DIR = 'D:\victory-test\data'
```

Alternatively, copy [victory.example.toml](victory.example.toml) to
`victory.toml` and edit `[paths]`, or use `VICTORY_CONFIG` to select an
existing config file. Nonempty path environment variables take precedence
over the file. Leave `game_dir` and `test_titles` unset for synthetic-only
work. For separately authorized title-dependent checks, `VICTORY_GAME_DIR`
sets the primary input directory and `VICTORY_TEST_TITLES` supplies
semicolon-separated directories to tools that read it. The NVIDIA
PowerShell launcher clears inherited `VICTORY_*` overrides except its
listed path and SDK variables, so run the Cargo regressions directly.

For work that specifically needs the diagnostics feature, build it with
the separate Cargo profile. The checkout launcher can select
`target\diag\victory.exe` with `-Build diag`.

```powershell
cargo build --locked --profile diag -p victory --features diagnostics
```

## Development audit and historical results

| Latest deduplicated audit | Total |
| --- | ---: |
| Attempts | 177 |
| Valid launches | 166 |
| Measured runtime | 14,583 seconds |

These totals describe the development audit. The audit tracks launch
validity and elapsed runtime. Compatibility, rendering correctness and
performance require their own verification.

**Historical FPS observations (unverified for current public builds).**
Earlier private runs reported roughly 26–30 rendered FPS in the opening
rooms on an RTX 5070 12 GB at 1440p with the Series X profile and DLSS
Quality, and 15–17 rendered FPS in the same rooms on an earlier Series S
configuration. The earlier comparison changed the base and the render
profile. Historical Streamline multipliers came from its own counters.
Generated frames and rendered FPS are separate measurements.

The public build exposes F1 settings, F3 counters, Series S and Series X
profiles, and optional vendor upscaling and frame generation. The default
renderer uses estimates for indirect light and reflections with the title's
ray tracing disabled. Shader compilation can cause stutter on first use.
Private diagnostic builds, laptop memory experiments and synthetic
measurements apply to their recorded revisions, hardware and workloads.
Public release behavior and gameplay performance need release-specific
measurements.

## Upstream and project history

The project compared Leonida, Marvisak's VIctory, fxceless's fork, the
7900 XTX fork, Belobug's and DexNom's forks, CGBJ's cool_fox, Kelvaroq's,
Neptune, xcl and foxhound. On 2026-11-26 the fork adopted foxhound
(`02fc18a`, GPL-3.0-or-later) as its base and kept its history. The fork
adds its launcher and SDK fetchers, F1 and F3 controls, a water lighting
toggle, and frame-generation controls. Foxhound's README documents the
base renderer and its known limitations. [Foxhound README](docs/README-foxhound.md)

## How it works, and the findings

- [docs/README-foxhound.md](docs/README-foxhound.md): foxhound's own README
  (set-up by hand, warming up, its switches).
- [docs/troubleshooting.md](docs/troubleshooting.md): common errors and what
  to do about them.
- [docs/architecture.md](docs/architecture.md): the layer's parts.
- [docs/findings.md](docs/findings.md): measurements behind the choices.
- [docs/dlss.md](docs/dlss.md): DLSS and Frame Generation.
- [docs/linux-proton.md](docs/linux-proton.md): building on Linux and first
  runs under Proton (experimental).
- [docs/fork-ray-tracing.md](docs/fork-ray-tracing.md): the title's ray tracing
  and the light estimate.
- [docs/asset-policy.md](docs/asset-policy.md): what may and may not be in this
  repository.
- [docs/crash-addresses.md](docs/crash-addresses.md): the stops seen most often,
  by their address in `crashes.log`, with what is known of each.

## Credits

A tree of other people's work with a little on top; the history is kept.

- **[foxhound](https://github.com/readmet3xt-lab/foxhound)** by
  readmet3xt-lab: the base of this fork since 2026-11-26, and through it:
- **[VIctory](https://github.com/Marvisak/VIctory)** by Marvisak and its
  contributors: the loader, the runtime services, the Direct3D 12 back end and
  the shader recompiler.
- **[fxceless/victory-fork](https://github.com/fxceless/victory-fork)**,
  **[avatarmanz/VIctory-7900XTX](https://github.com/avatarmanz/VIctory-7900XTX)**,
  **[codec-d/cool_fox](https://github.com/codec-d/cool_fox)**,
  **[DexNom/VIctory](https://github.com/DexNom/VIctory)**,
  **[Belobug/VIctory-Belobug-AMD](https://github.com/Belobug/VIctory-Belobug-AMD)**
  and the others foxhound's README names.
- Everyone who sent pull requests to this fork before the move; that work is
  in the history, on the branch that was `main` until then.
- Testing save sharing (F1 > EXPORT SAVE / IMPORT SAVE) with their own saves, in
  [discussion #520](https://github.com/trustno1-coder/VIctory-NVIDIA/discussions/520):
  [DueTonight](https://github.com/DueTonight) and
  [mikan123pro](https://github.com/mikan123pro).
- NVIDIA Streamline, DLSS and Reflex are NVIDIA's; they are loaded at run time
  from a folder you supply.
- Much of this fork's code was written with
  [Claude Code](https://claude.com/claude-code).

## License

GPL-3.0-or-later, as VIctory and foxhound. See [LICENSE](LICENSE); the one file
that is not covered is named in [docs/asset-policy.md](docs/asset-policy.md).
