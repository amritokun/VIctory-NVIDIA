# PC display settings in the game's own Settings menu

VIctory shows the PC settings the console build hides inside the game's
own Settings: the **Graphics** tab, added after the console's tabs, and a
**Video** section on the **Display** tab:

- **Resolution** — the output sizes the host's monitors offer (1280x720
  and up, even dimensions, up to 3840x2160), always including 2560x1440
  and 3840x2160. Takes effect at the next start, with the Series X
  profile.
- **Refresh Rate** — 60 Hz plus the host monitor's higher rates.
- **VSync** — Off / Every Refresh / Every Second Refresh, applied to how
  frames are presented once the row has been changed (see below).
- **Triple Buffering** — shown for completeness; VIctory's present path
  keeps its own buffering.
- **Window Mode** — Windowed / Borderless / Fullscreen, applied live to
  the title's window.

The Monitor row the console build has in that section is hidden. The
console build has no text for any of it: VIctory supplies the labels,
descriptions and value names, in English (see [Text](#text)).

Window Mode and VSync are read back from the game's own committed
settings (what Accept saved), a few times a second. The feature only
runs on the retail build it was verified against; on any other build, or
with `VICTORY_PC_SETTINGS=0`, nothing changes. Nothing of it is in
VIctory's F1 menu.

VIctory keeps the two choices the game cannot keep for it in
`pc-settings.txt` in its home folder (`VICTORY_HOME`, else
`%LOCALAPPDATA%\victory`): `resolution=WxH` and `vsync=<n>`, one
`key=value` line each.

## Text

The console build ships no strings for these rows, so their labels,
descriptions and headers would be blank. The game's UI looks every text
up by key (the joaat of the key's name) through one function
(`0x14375D280` in the retail build). VIctory patches that function's
first instruction so that `crates/victory-gpu/src/pc_text.rs` is asked
first. A key VIctory knows gets VIctory's English. Any other key goes on
to the game's own dictionaries, as before. VIctory answers:

- the Graphics tab's title and the headers of its Graphics and Advanced
  Graphics sections;
- the labels and descriptions of the Graphics section's rows, and of the
  Advanced Graphics rows, except five whose settings are not known (see
  below);
- the Video section's header, and the labels and descriptions of its rows;
- the names of the Resolution (`2560 x 1440`), Refresh Rate (`120 Hz`),
  Window Mode (`Windowed`, `Borderless`, `Fullscreen`) and VSync (`Off`,
  `Every Refresh`, `Every Second Refresh`) values.

The game knows these rows only by hashes: their label and description
keys and the names of the settings they change. A row's English is
written for the setting whose name hashes to the row's (a few label keys
hash from their own names too, such as `gfx_grass_lod`). Four Advanced
Graphics rows' settings match no name tried, so what they change is not
known and they stay blank: the row after Alpha Transmission, the one
before Ray-Traced Sun Shadows, the one after Ray-Traced Dynamic Shadows
and the one after Water Physics Quality.

Seven Advanced Graphics rows have no label key at all: their settings'
attributes name none (Sharpening's setting has no attributes). VIctory
gives six of them keys of its own as their widgets are made: at the end
of the widget constructor (`0x1423A3289`), a widget that came out without
a label whose setting's name hash is in `pc_text::LABELS` gets that
entry's label and description keys. They read Texture Streaming Quality,
Lens Flare Resolution Divider, Pedestrian Texture Quality, Sharpening,
Water Reflection Width and Water Reflection Height. The seventh, right
after Pedestrian Texture Quality, is of a setting no name tried matches
(`0xB44951E0`) and stays blank.

The Resolution, Refresh Rate, Window Mode and VSync rows are the game's
stepper, which shows its value looked up as a text key, as the quality
rows show "High". VIctory's rows step through keys of their own — a
row's first key plus the value's index (`pc_text::value_key`) — under
which the values' names are registered the first time a row is built.

## Window Mode

The game itself has no window-mode code (it was stripped from the
console build), so VIctory applies the row's value to the title's window:

- **Windowed** — the overlapped window the title made (its own style is
  put back), the output as its client area, scaled down where needed so
  the window fits the work area of its monitor, and centred there.
- **Borderless** — a borderless popup at the game's output size (scaled
  down, proportions kept, where the monitor is smaller), centred on the
  monitor it is on.
- **Fullscreen** — a borderless popup covering the whole monitor; the
  picture is scaled to it. There is deliberately no exclusive-fullscreen
  mode: on a flip-model swap chain it buys nothing over borderless, and
  it would fight frame generation and tearing.

A change applies within a quarter of a second of Accept. The present
thread only notices it and posts it to the window's own thread, which
does the restyle. The swap chain's buffers keep the game's output size
whatever the window's size: Windows scales the picture to the window, so
no buffers are made again and frame generation runs on across a change.
At the start, a borderless or fullscreen row saved earlier is taken when
the title makes its window if the game's settings are there by then,
else with the first frames. A value past the row's three leaves the
window as it is.

`VICTORY_FULLSCREEN=1` (F1's FULLSCREEN (NO BORDER)) works as before: the
title's window is a popup covering the screen from the start
(`VICTORY_FULLSCREEN_RES=WxH` for another size), and the Window Mode row
is then not followed.

## VSync

The game's saved default VSync is "every second refresh": followed from
the start, it would halve the frame rate of everyone who never opened
the row. So VIctory presents as it always did (at once, tearing where the
swap chain allows it) until the row is changed — in this session, or in
an earlier one (`vsync=` in `pc-settings.txt`). From then on the row is
followed, and each value it takes is saved:

| VSync row | present |
|-----------|---------|
| off (0) | as before: at once, tearing where allowed |
| every refresh (1) | `Present(1)` |
| every second refresh (2) | `Present(2)` |

`VICTORY_TEARING=0` still keeps every present from tearing. Removing the
`vsync=` line from `pc-settings.txt` (with the game closed) goes back to
the stock presents until the row is changed again.

## Resolution

The Resolution row's values come from the host's displays (`modes()` in
`crates/victory-gpu/src/display_settings.rs`): every enumerated mode at
least 1280x720, even in both dimensions, up to 3840x2160, deduplicated
and sorted — so the list is the same on every run. Each value is named
`W x H` (`2560 x 1440`).

The pick is VIctory's, not the game's. Changing the row saves it at once
as `resolution=WxH` in `pc-settings.txt` and leaves the game's settings
alone, so Accept neither needs it nor undoes it. The row shows the pick,
this session's or else one saved earlier, and the session's output size
while there is none. The pick takes effect at the next start, not live:
that start prepares the title's image for it as its output size. This
happens with the Series X profile only. The Series S profile keeps its
preset's sizes and leaves the line unused. 3840x2160 is the stock output
and needs no patch. A size the row does not offer (a hand edit, another
monitor) is ignored with a line saying so. The title itself is told of
one display mode only, the session's output size, as before.

## Refresh Rate

The row offers 60 Hz plus the host monitor's higher rates
(`refresh_rates()`), plus `VICTORY_DISPLAY_REFRESH=<hz>` (61–240) when
set, each named `N Hz`. It shows the offered rate nearest the game's
refresh-rate setting. A pick is written into that setting as `{N, 1}`,
and Accept commits it with the other rows. VIctory does not apply it: the
mode list the title is told of stays 60 Hz (plus
`VICTORY_DISPLAY_REFRESH`), and the display keeps its own refresh rate.

## Switches

| variable | effect |
|----------|--------|
| `VICTORY_PC_SETTINGS=0` | turns the whole feature off |
| `VICTORY_FULLSCREEN=1` | the older borderless switch: a popup covering the screen from the start; the Window Mode row is then not followed |
| `VICTORY_TEARING=0` | no tearing presents, whatever the VSync row says |
| `VICTORY_DISPLAY_MODE=WxH` | the display mode reported to the title at start |
| `VICTORY_DISPLAY_REFRESH=<hz>` | an extra refresh rate in the reported mode list and in the Refresh Rate row |
