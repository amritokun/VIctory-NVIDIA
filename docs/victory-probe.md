# Comparable runs: the world clock, victory-probe and tools/bench.ps1

Two runs of the same build at the same place can differ by a factor of three when they are taken at
different in-game hours. On an RTX 4060 Ti 8 GB (Series X, 1080p to 1440p, DLSS balanced) the same spot
ran at about 16 fps at night and about 6 fps at noon: GPU time went from about 55 ms to 156 ms a frame as
the card went further past its budget. An unattended overnight run of seven builds, two rounds each, came
out slower in the second round for every build, the base included, by up to 3x. Any A/B between builds
or switches has to hold the time of day still first.

This page covers three things that do that:

- `VICTORY_IMAGE_HOLD` and `VICTORY_IMAGE_HOLD_AFTER_S` (in the layer): hold words of the title's image
  at fixed values, from some seconds after the start.
- `tools/victory-probe`: finds where the world clock lives in your copy of the title, and holds it.
- `tools/bench.ps1`: unattended runs, one variant after another, with the clock held, medians to a CSV.

Nothing of the title is stored in the repository (docs/asset-policy.md). The probe finds the clock's words
on your machine and keeps them in `%LOCALAPPDATA%\victory\probe\probe.cfg`.

## Finding the clock (once per build of the title)

Build it with `cargo build --release -p victory-probe`, start the game, load a save and stand in the
world (not paused, not in a menu). Then:

```powershell
target\release\victory-probe.exe find clock 60
```

It watches every 32-bit word of the image's writable memory for 60 s and lists those that only ever step
up by one, 0 to 59. Two kinds show up:

- a word stepping once a second with a date and the real time beside it: that is Windows' clock, copied
  by the title; not this one;
- a word stepping every few seconds (3 to 13 s a game minute in the title tested; the rate varies) with a
  word in 0..23 just before it, often with a day, a month and a year before that: the world's minute and
  hour. These are listed first.

There are several copies of the world's clock, and only one is the source: the title writes the others
from it every frame, so holding a copy holds nothing (the light keeps moving). `find clock` therefore
moves each likely copy by 30 minutes and watches: the source keeps the value and the other copies follow
it; a copy is put back within a frame. It names the source and prints the two `set` lines.

Save them and check that the light changes:

```powershell
target\release\victory-probe.exe set minute img+0x<offset of the minute>
target\release\victory-probe.exe set hour img+0x<offset of the hour>
target\release\victory-probe.exe time 12:00
```

## Holding it

- `victory-probe hold 12:00` sets the clock and holds it until the game ends. Start it once the world is
  loaded; `tools/bench.ps1 -Clock 12:00` does that for each run.
- `victory-probe hold-args 12:00` prints the `--set` lines for the layer's own hold, so no other program
  has to run: `VICTORY_IMAGE_HOLD=hour=<offset>:4=12,minute=<offset>:4=0` and
  `VICTORY_IMAGE_HOLD_AFTER_S=120`. The delay matters: while the title starts, those words may be
  something else, and the hold writes ten times a second from the moment it begins.
- `victory-probe menu` is a small console menu (time, freeze, pos, spots); `victory-probe serve <file>`
  runs commands appended to a file, for scripts.

Any fixed hour works as long as the runs compared use the same one. Noon is much heavier on an 8 GB
card than night.

## The rest of the probe

- `find pos <keys file>`: the player's position, read only. The game must have been started with
  `--set VICTORY_KEYS_FILE=<keys file>` and no gamepad connected: the probe walks the player through that
  file and keeps the floats that move with them. `pos` then prints where the player is, and `spot <name>`
  notes the place.
- `scan start|next|show`: a generic search over the title's memory (by value, range, increased,
  decreased, changed, unchanged), for words not covered above.
- `read` / `write <address> <type>`; addresses like `img+0x1234` or `[img+0x10]+0x90`.

Writing the position does not move the player in the title tested: the copies it finds are put back
within about two seconds, so the physics keeps its own. A teleport is not part of the probe.

## tools/bench.ps1

```powershell
.\tools\bench.ps1 -Game D:\game -Variants 'base','hot=VICTORY_PASSES_HOT=500' -Repeats 2 -Clock 12:00
```

For each variant and repeat it starts the game with a keys file, presses Enter until the world draws more
than 1,500 draws a frame, holds the clock (`-Clock`), waits a warm-up (`-WarmupSec`, not measured),
stands still turning the camera (`-IdleSec`), walks a short loop (`-WalkSec`), saves two screenshots and
closes the game with the window's close command. From the log it takes medians of fps, the CPU's
preparing time, GPU time, how far past the budget the card was, dropped draws and refused first uploads,
and appends a row to `bench\results.csv` in the working folder. A variant is
`name[@exe][=VAR=VALUE;VAR2=VALUE2]`: switches go as `--set`, and an exe in the game folder replaces
`-Exe`.

Even with the clock held, a card that sits past its budget makes runs differ: how much Windows pages
depends on the order textures arrived in. Read the GPU time and the `over_mb` column beside the fps, and
compare the CPU's preparing time on runs where the GPU was not paging.
