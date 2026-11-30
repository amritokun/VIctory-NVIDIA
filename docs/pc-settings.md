# PC display settings in the game's own Settings menu

VIctory shows the PC settings the console build hides inside the game's
own Settings: the **Graphics** tab, added after the console's tabs, and a
**Video** section on the **Display** tab:

- **Resolution** — the output sizes the game window's display offers
  (1280x720 and up, even dimensions, up to 3840x2160), always including 2560x1440
  and 3840x2160. With the Series X profile it changes the output when the
  settings are saved (see below).
- **Refresh Rate** — 60 Hz plus the higher rates of the game window's display, VIctory's
  own; Fullscreen switches the monitor to the chosen rate when the menu is
  left (see below).
- **VSync** — Off / Every Refresh / Every Second Refresh, VIctory's own:
  applied to how frames are presented when the menu is left; the game's
  vSync setting is never written (see below).
- **Triple Buffering** — Off / On, VIctory's own: on keeps the eight swap
  chain buffers every swap chain has, off two, as before multi-frame
  generation; applied when the menu is left (see below).
- **Window Mode** — Windowed / Borderless / Fullscreen, VIctory's own:
  applied to the title's window when the menu is left, without changing
  the game's own settings.
- **DLSS Frame Generation**, **Frame Generation Type** and **DLSS Model**
  — the launcher's own choices of the same names, whose values come from
  and go to `victory-settings.txt`, the file the F1 menu saves (see
  [The launcher's rows](#the-launchers-rows)).
- **Console**, **Series X Picture**, **Series S Render Resolution**,
  **Upscaler** and **DLSS Quality** — the launcher's console and picture
  choices, on members the console build never shows (see
  [The VIctory rows](#the-victory-rows)).

Three more members of the console build's video settings carry the
launcher's rows: the Monitor row's (`outputIndex`) is DLSS Frame
Generation's, `frameRateLimit`'s (on the console's Internal tab, never
shown) Frame Generation Type's, and `uiOverlay`'s (likewise) DLSS Model's
— built as a stepper through a gate at the widget factory's bool path.
Their values are kept by VIctory and written to the launcher's file, never
to the game's settings; the members are left as the game has them. The
console build has no text for any of it: VIctory supplies the labels,
descriptions and value names, in English (see [Text](#text)).

There is no Monitor row. Under VIctory the title never acts on
`outputIndex`: the device setup's copy of the adapter and output indexes
into the device settings is patched to zero (`ADAPTER_COPY`), and the
settings' apply never reads it. Which display the game is on is VIctory's
window, which the player moves; the Resolution and Refresh Rate rows
follow it (see [Resolution](#resolution)). A host-side Monitor row that
moves the window would need a row with no member behind it, as
AwkGrep256's row-append code in #1382 adds, and is left for a separate
change.

The Triple Buffering row is a bool, which the console build shows as a
toggle; the same gate sends it to the stepper, with Off and On, and the
Upscaler and DLSS Quality rows' bools too. The Console and the two picture
rows are enums, which the factory builds as dropdowns: a gate of their
own sends them to the stepper.

Refresh Rate, Window Mode, VSync and Triple Buffering are VIctory's own
rows: their choices are kept by VIctory and applied by the layer a few
times a second, and the game's settings are never written for them. Until
the Refresh Rate and Window Mode rows are chosen, the layer goes by what
the game committed for them (read, never written), so that an earlier
session's value stays. The feature only runs on the retail build it was
verified against; on any other build, or with `VICTORY_PC_SETTINGS=0`,
nothing changes. Of the rows here, the launcher's three and four of the
VIctory rows are in VIctory's F1 menu as well (FRAME GENERATION, FRAME
GEN TYPE and DLSS MODEL; CONSOLE, SERIES X PICTURE, SERIES S PICTURE and
DLSS there).

VIctory keeps the choices the game cannot keep for it in
`pc-settings.txt` in its home folder (`VICTORY_HOME`, else
`%LOCALAPPDATA%\victory`): `resolution=WxH`, `refresh=<hz>`,
`window=<0|1|2>` (Windowed, Borderless, Fullscreen), `vsync=<n>` and
`triple=<0|1>`, one `key=value` line each.

## When a change applies

The console menu has no key that saves: it applies its working copy and
saves its settings when it is left, asking SAVE SETTINGS? first after a
change that needs the device reset (the graphics and video settings).
YES applies and saves; NO puts the old settings back. The rows follow
that. A Resolution pick is kept by VIctory: saved when the menu is left
and applied at the next start, dropped by that NO (see
[Resolution](#resolution); live only with `VICTORY_LIVE_RESETS=1`,
experimental), through hooks at the menu's close (`0x23A59A0`) and revert
(`0x23A7180`). The Refresh Rate, Window Mode, VSync and Triple Buffering
rows, the launcher's and VIctory's rows keep their choices the same way,
and never write the game's settings: a row that writes no title member
never hands the title a changed setting. Left with the menu, a choice is
saved and the layer takes it within a quarter of a second (see
[VSync](#vsync),
[Window Mode](#window-mode), [Refresh Rate](#refresh-rate),
[Triple Buffering](#triple-buffering),
[The launcher's rows](#the-launchers-rows) and
[The VIctory rows](#the-victory-rows)).

The stock Graphics rows — the Graphics and Advanced Graphics sections'
own rows — are the exception: the title applies them with its
graphics-device reset, which hung in game, so a change to them is kept
for the next start instead (see
[Stock Graphics rows](#stock-graphics-rows)). Its choices are kept in the
same file, as `stock=<hash>:<type>:<value>,...`.

Before SetSettings runs, VIctory looks at what it is handed
(`crates/victory-gpu/src/settings_accept.rs`, from the caves at Accept and
at the menu's apply): the object Accept builds from the current settings,
and the working copy itself, which the menu's apply hands over when the
menu is left and the copy still differs from the current settings. It
logs every field of the video settings the working copy
changes — its offset, old and new value, the member where VIctory knows
it — and their count, so a run says what the title was asked to change
when it resets its device. Three rules keep changes from the title (see
[Stock Graphics rows](#stock-graphics-rows)): at every output the
Graphics tab's own rows are put back as the current settings have them —
their changes kept for the next start — and the render-scaling row never
reaches SetSettings with a scene past 2560x1440, whether the menu changed
it or a new output outgrew the value it keeps.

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
- the labels and descriptions of the Graphics section's rows and of the
  Advanced Graphics rows, except the descriptions of five rows whose
  attributes name no description key (see below);
- the Video section's header, and the labels and descriptions of its rows;
- the Upscaling section's header, and the labels and descriptions of the
  Console, Series X Picture, Series S Render Resolution, Upscaler and DLSS
  Quality rows;
- the names of the Resolution (`2560 x 1440`), Refresh Rate (`120 Hz`),
  Window Mode (`Windowed`, `Borderless`, `Fullscreen`), VSync (`Off`,
  `Every Refresh`, `Every Second Refresh`), Triple Buffering (`Off`,
  `On`), DLSS Frame Generation (`Off`, `2X` to `6X`), Frame Generation
  Type (`Auto`, `DLSS`, `FSR 3`, `FSR 4 (Experimental)`), DLSS Model
  (`Default`, `Auto`, `K`, `J`, `M`, `L`), Console (`Series X`, `Series S
  (Faster)`), Series X Picture (`2560X1440`, `1080P TO 1440P`,
  `3840X2160`), Series S Render Resolution (`1280X720 (The Game)`,
  `1113X626`, `960X540`, `640X360 (Fastest)`), Upscaler (`Auto`, `Title`,
  `DLSS`) and DLSS Quality (`Quality`, `Balanced`, `Performance`,
  `Ultra Performance`, `DLAA (Native)`, `Off`) values.

The game knows these rows only by hashes: their label and description
keys and the names of the settings they change. A row's English is
written for the setting whose name hashes to the row's (a few label keys
hash from their own names too, such as `gfx_grass_lod`). The stock
Graphics tab's 77 rows (69 with a label key, 8 without) have their
English in two places, and `pc_text.rs` is asked first: it holds #1981's
wording for the 64 rows it had text for, which the menu keeps, and
answers every other key from
`crates/victory-core/src/settings/stock_labels.rs`, #1382's English for
all 77 rows: the rows after Alpha Transmission, before Ray-Traced Sun
Shadows, after Ray-Traced Dynamic Shadows and after Water Physics
Quality (Ray tracing BVH quality, Parallax occlusion mapping, Upscaling
mode and Wave simulation quality), whose settings #1981 had not matched,
and the Monitor row. No stock row's label is blank.

Eight Advanced Graphics rows have no label key at all: their settings'
attributes name none (Sharpening's setting has no attributes). VIctory
gives them keys of its own as their widgets are made: at the end of the
widget constructor (`0x1423A3289`), a widget that came out without a
label whose setting's name hash is in `pc_text::LABELS` gets that
entry's label and description keys. They read Texture Streaming Quality,
Lens Flare Resolution Divider, Pedestrian Texture Quality, Accessory
Texture Quality, Sharpening, Distant Object Quality, Water Reflection
Width and Water Reflection Height. A setting's name is hashed as
written, unlike a text key, which is lowercased first: so
`pedPropMaxTextureQuality`, which no lowercased name matched, is
`0xB44951E0`.

The same widget-constructor tail fills in what the attributes left out.
HELP, chained after LABELS, gives a widget whose description key is still
0 the help key of the table at `pc_text::EXTRA_HELP` when its label key is
one of the five stock rows that name no description (Alpha Transmission
and the four Ray-Traced shadow rows), so those read VIctory's
`victory_stock_*_desc` help. And the page's own per-tab build, at its call
to `0x239E0A0` (`0x239D631`), runs `victory_stock_groups` before the
displaced call: a group the title builds without a label key that holds a
row `pc_text::HEADINGS` names gets that heading's key in its label field
(`+0x10`), so the Display and Advanced groups are titled
`victory_stock_group_display` and `victory_stock_group_advanced`. A group
already titled, or holding none of those rows, is left as it is.

VIctory's members add rows to the page's widget pool past the stock
count, so the pool's constructor call (`0x5B038BA`, 5 bytes) is hooked
too: the capacity the `0xB74AE5DD` tunable gave is raised by
`POOL_EXTRA` (16) before the displaced call, and the cave jumps back to
the instruction after it, where the function's own branch for a failed
allocation also lands.

The Resolution, Refresh Rate, Window Mode, VSync, Triple Buffering and
launcher rows are the game's stepper, which shows its value looked up as
a text key, as the quality rows show "High". VIctory's rows step through
keys of their own — a row's first key plus the value's index
(`pc_text::value_key`) — under which the values' names are registered the
first time a row is built.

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
  picture is scaled to it, and the monitor runs at the Refresh Rate
  row's rate (see [Refresh Rate](#refresh-rate)). There is deliberately
  no exclusive-fullscreen mode: on a flip-model swap chain it buys
  nothing over borderless, and it would fight frame generation and
  tearing.

A change applies within a quarter of a second of the menu being left.
The present thread only notices it and posts it to the window's own
thread, which does the restyle and any refresh-rate change. The swap
chain's buffers keep the game's output size whatever the window's size:
Windows scales the picture to the window, so no buffers are made again
and frame generation runs on across a change. The row is VIctory's own
(`window=` in `pc-settings.txt`): its choice is never written to the
game's adapterIndex.
At the start, a borderless or fullscreen choice saved earlier is taken
when the title makes its window if the game's settings collection is
there by then, else with the first frames. Until the row is chosen, the
window goes by the game's committed adapterIndex; a value past the row's
three leaves the window as it is.

`VICTORY_FULLSCREEN=1` (F1's FULLSCREEN (NO BORDER)) works as before: the
title's window is a popup covering the screen from the start
(`VICTORY_FULLSCREEN_RES=WxH` for another size), and the Window Mode row
is then not followed.

## VSync

The VSync row is VIctory's alone: it never writes the game's vSync
setting, so never hands the title a changed setting. The reset is
triggered by the title's settings-change detector (vSync, refreshRate,
tripleBuffered, outputIndex, resolution and graphics fields); 2 of 3
observed resets at a 3840x2160 output hung, both same-size; the hang's
own cause is not identified (the title's settings apply never reads
vSync). VIctory's presents are all the row sets. Its choice
is kept as the Resolution row's is (see
[When a change applies](#when-a-change-applies)): left with it, the menu
saves it as `vsync=` in `pc-settings.txt`, and the presents take it
within a quarter of a second; NO drops it.

| VSync row | present |
|-----------|---------|
| Off (0) | as before: at once, tearing where allowed |
| Every Refresh (1) | `Present(1)` |
| Every Second Refresh (2) | `Present(2)` |

Until the row is changed — in this session, or in an earlier one —
VIctory presents as it always did, which is Off, and the row shows Off,
whatever the game's own setting holds (its saved default is "every
second refresh", which would halve everyone's frame rate).

Through DLSS Frame Generation's swap chain, which takes no more than
`Present(1)`, every second refresh is every refresh, and VSync runs only
where its build says it does (see
[dlss.md](dlss.md#turning-frame-generation-on-and-off-while-playing)).

`VICTORY_TEARING=0` still keeps every present from tearing. Removing the
`vsync=` line from `pc-settings.txt` (with the game closed) goes back to
the stock presents until the row is changed again.

## Resolution

The Resolution row's values come from the host's displays (`modes()` in
`crates/victory-gpu/src/display_settings.rs`): every enumerated mode at
least 1280x720, even in both dimensions, up to 3840x2160, deduplicated
and sorted — so the list is the same on every run. Each value is named
`W x H` (`2560 x 1440`).

A pick is kept for the next start: saved as `resolution=WxH` in
`pc-settings.txt` when the menu is left, dropped by its NO, and the next
start begins at it. The game's own resolutionFullscreen setting is never
written, so the game never resets its device for the row. A live change
goes through that device reset, and in game the title's device reset hung
(two of three observed same-size resets at a 3840x2160 output, and a
VSync change's under frame generation); until that is found, the live
change is only there for investigating it, with
`VICTORY_LIVE_RESETS=1`, experimental and off by default — the one switch
for every row that goes through the reset (see
[Stock Graphics rows](#stock-graphics-rows)).

With `VICTORY_LIVE_RESETS=1` and the Series X profile the output
follows the row live (but see below for two cases where it does not). A
pick goes into the menu's working copy as the other rows' picks do (the
game's own resolutionFullscreen setting), so the menu counts it as a
change: SAVE SETTINGS? YES when the menu is left applies it, and NO puts
the size back. The game then resets its graphics device and makes its
output at the new size: the output targets, the UI's and the scene's.
VIctory's swap chain takes the size of what the game presents, and in
Windowed and Borderless the window follows it. The log says `settings
rows: Resolution WxH saved; the game resets its device to it now`, then
`the swap chain's buffers were made again for another size or format`.
The size is also saved, and the next start begins at it.
A saved size the row does not offer (a hand edit, another monitor) is
ignored at the start with a line saying so.

The sizes, and the Refresh Rate row's rates, come from exactly one
display: the one the game's window is on (the nearest to it), which is
also the display whose rate Fullscreen changes. Its list is read once per
display, the first time the window is on it (`display modes and refresh
rates offered to the game`, with the display's name).
Before the window is there — at the start, where the saved size is
checked and the native output's default size is taken — that is the
primary display, whose size `native_1440p::size` also goes by. So a size
picked while the window was on another display can be refused at the
next start (with the line above) if the primary display does not list
it. The mode the title is told of at the start (`dxgi::display_size`)
is no display's: `VICTORY_DISPLAY_MODE`, else 3840x2160.

With frame generation running, the reset goes through VIctory's own swap
chain: frame generation's is put away when the game destroys its upscaler
and comes back once the game upscales again, as Streamline's guide
requires across a change of resolution (see
[dlss.md](dlss.md#turning-frame-generation-on-and-off-while-playing)).

Every Series X session with the rows runs the native output path, so
that it can change: at the saved size, else at the size
`VICTORY_NATIVE_1440P=1` asks for (`VICTORY_NATIVE_SIZE`, else 2560x1440
on a 16:9 monitor and the monitor's shape on another), else at the stock
3840x2160 (its scene the stock 2560x1440, as before). The scene is drawn
at the output's size, 3840x2160's at the stock 2560x1440; with
`VICTORY_RENDER_1080P=1` 1080 lines high, with a DLSS mode at the mode's
share — the temporal scale follows each change. The Series S profile
keeps its preset's sizes: there the row keeps its pick for a Series X
start, saved when the menu is left. The title itself is told of one
display mode only, the size the session starts at.

Two cases keep a session's output as it starts even with
`VICTORY_LIVE_RESETS=1`, a pick waiting for the
next start as on Series S. With `VICTORY_NATIVE_4K=1` (no DLSS) and no
saved size, the session keeps the stock path, whose full-size scene that
switch asks for. And DLAA's scene is the output's full size, which the
title has no room for past its own 2560x1440: DLAA is kept only where
the starting output has no more pixels than that (else the scene is at
Quality's share), and with it the output does not change live.

What the native output path patches (`apps/victory/src/native_1440p.rs`
before the image is mapped, `apps/victory/src/pc_settings.rs` after):

- The UI memory pool (two legacy 3840x2160 UI surfaces and two output
  targets) and the scene pool are sized for 3840x2160, the largest size
  the row offers (or for the starting size, where that is larger). The
  UI pool is 128 MiB whatever the size (82 MiB were enough for 1920x1080,
  94 MiB for 2560x1440, 98 MiB for 2560x1600; the stock title has 64 MiB
  and no legacy surfaces). The scene pool, the title's 64 KiB units the
  scene's targets go in, is made 1597 MiB (710 MiB, the stock size, is
  enough up to 2560x1440's area) by `apps/victory/src/heap_budget.rs`,
  which moves its array of one entry per unit to a section of its own as
  it does for `VICTORY_SCENE_POOL_MB` (the larger of the two is made); a
  unit no target uses costs no memory. The UI pool's check of what a size
  leaves over (`int3` at `0x247AF2D`) no longer stops a smaller one.
- The title keeps two output buffers. Its tripleBuffered setting made
  three — three legacy surfaces and three output targets, more than the
  pool holds (the allocator's `int3` at `0x56A2AFD`); the Triple
  Buffering row still sets VIctory's swap chain (see below).
- The menu's apply of its working copy (`0x23A5A50`: YES, leaving the
  menu) first makes the size in the copy the output. The settings-store
  stub writes that output into every settings store — the copy the
  game's SetSettings keeps for its device reset among them — and the
  temporal pass takes its scale from VIctory's page. SetSettings then
  finds a new output size and resets the device.
- The reset's callback that makes the output targets and the UI pool
  (`0x248D810`) did that only when the legacy UI flag changed; it now
  also does it when the output size changed, the legacy UI surfaces (and
  with the first of them the pool) freed for it too.

The title snaps the size it starts at to the nearest mode of its own
table: 1280x720, 1664x936, 1920x1080, 2560x1440 and 3840x2160, all 16:9.
The prepared image puts the starting size in that table instead of
2560x1440, so every size the row offers is used as it is, 2560x1600 and
1920x1200 too; a size the table has already is then in it twice, which
the match does not mind. A change while it runs is taken as it is.

## Refresh Rate

The row is VIctory's own. It offers 60 Hz plus the higher rates of the
display the game's window is on (`refresh_rates()`; see
[Resolution](#resolution) for which display), plus `VICTORY_DISPLAY_REFRESH=<hz>` (61–240)
when set, each named `N Hz`. A pick is kept until the menu is left, then
saved as `refresh=<hz>` in `pc-settings.txt` and taken by the layer within
a quarter of a second; NO drops it. The game's refresh-rate setting is
never written, so the row never hands the title a changed setting. Until
the row is chosen, it shows the offered rate nearest the game's committed
setting, which the layer reads and goes by.

In Fullscreen, VIctory switches the window's monitor to the rate the row
shows, at the monitor's current resolution
(`crates/victory-gpu/src/window_mode.rs`). The mode is one the monitor
lists (`EnumDisplaySettingsW`): the first at its current size, bit depth
and scan whose frequency is exactly that rate. The row's rates are those
lists' own frequencies, so a 119.88 Hz mode is offered as `119 Hz`, and
`120 Hz` is a mode of its own. It is set with
`ChangeDisplaySettingsExW(..., CDS_FULLSCREEN)`, a temporary change, on
the window's own thread like the restyle, never on the present thread: a
mode change holds its caller for about a second. The log says
`display settings: Fullscreen refresh rate N Hz`. A rate the monitor
lists no mode for at its current size, or one it refuses, is logged once
with the rate and the size, and Fullscreen goes on at the monitor's
rate.

Nothing changes for 60 Hz, the game's default (so that Fullscreen
changes nothing for whoever never picks a rate), for a rate the monitor
runs at already, or in Windowed and Borderless: the desktop's rate is
kept. The monitor's own mode, saved before the first change, is put back
(`display settings: the monitor's own refresh rate N Hz is back`) when
the window leaves Fullscreen or the row goes back to 60 Hz, when the
window is destroyed, and when the title ends. A process that ends
without putting it back (a crash) leaves that to Windows, which is
reported to undo `CDS_FULLSCREEN` changes when their process ends. The
resolution is never changed. The rates the title is told of stay 60 Hz
(plus `VICTORY_DISPLAY_REFRESH`), and the VSync row keeps its meaning:
every refresh is every refresh at the new rate. Removing the `refresh=`
line from `pc-settings.txt` (with the game closed) goes back to the
game's committed setting until the row is chosen again.

## Triple Buffering

Every swap chain has eight buffers (`BUFFERS` in
`crates/victory-gpu/src/host.rs`), which multi-frame generation needs
(#1233). The row is VIctory's own, a stepper of Off and On: it never
writes the game's tripleBuffered setting (with the Series X profile,
three of its output targets are more than the UI pool holds; see
[Resolution](#resolution)). The game's saved default for the row is off,
so the layer goes by VIctory's choice alone: until the row is chosen — in
this session, or in an earlier one (`triple=` in `pc-settings.txt`) — the
swap chain keeps its eight buffers and the row shows On. A pick is kept
until the menu is left, then saved and followed: eight with it on, and
two with it off, as every swap chain had before; NO drops it. With two,
no more than one finished frame waits for the display: with VSync on, a
frame that misses a refresh holds up the one after it, so motion is less
smooth, for less input latency. With the stock presents (shown at once)
it changes little. The title's own output buffers stay two with the
Series X profile (see [Resolution](#resolution)).

A change is made within a quarter of a second of the menu being left, by
the path a change of the output's size takes: the presents sent ahead
are waited for, then `ResizeBuffers` runs with the new count and the
same size, format and flags. The log says
`settings rows: Triple Buffering saved as Off` (or `On`), then
`display settings: the swap chain has N buffers (Triple Buffering on)`
(or `off`). A swap chain made with the row off is made with two
(`presenting to a window ... buffers=2`); never chosen or on, it has
eight. Removing the `triple=` line from `pc-settings.txt` (with the game
closed) goes back to eight until the row is chosen again. The swap chain
has no frame-latency waitable object, so no maximum frame latency is set.

Frame generation's swap chain keeps its buffers: DLSS Frame Generation's,
whose options name the eight, and FSR 3's frame interpolation swap chain,
which keeps its own. The row is then not followed, which is logged once
(`display settings: the Triple Buffering row is not followed: ...`).

## The launcher's rows

The three rows the list above names together are the launcher's own
choices, shown where the player changes the rest of the picture's
settings:

| row | member | values |
|-----|--------|--------|
| DLSS Frame Generation | `outputIndex` | Off, 2X, 3X, 4X, 5X, 6X |
| Frame Generation Type | `frameRateLimit` | Auto, DLSS, FSR 3, FSR 4 (Experimental) |
| DLSS Model | `uiOverlay` | Default, Auto, K, J, M, L |

Their values are the launcher's (`VICTORY_MENU_FRAMEGEN`,
`VICTORY_MENU_FG_TYPE`, `VICTORY_DLSS_PRESET` in `victory-settings.txt`),
the same ones the F1 menu shows and saves: a value changed in either menu
is written to that file, and both menus show it from then on (the F1 menu
looks at every frame; `crates/victory-gpu/src/launcher_settings.rs` keeps
the values for the process). The values the launcher set at the start
are what the rows show first; a run started another way (no launcher)
shows each row's first value until a choice is made.

DLSS Frame Generation's range follows the run, as the F1 menu's: from Off
and 2X up to what the card's driver says it makes for each frame rendered
(2X on an RTX 40, up to 6X on an RTX 50), and what the Frame Generation
Type picked can change (FSR 3 shows 2X only). A value stored past the ones
offered — a 5X saved on an RTX 50, read on an RTX 40 — stays what it is
and is shown by its name; a step lands among the offered ones.

A choice is pending until the menu is left, and the menu's NO drops it,
as it does the Resolution row's (see
[When a change applies](#when-a-change-applies)). Left with the choice,
the menu writes it to `victory-settings.txt`, which the next start
applies, and asks the run for what it can take at once:

- **Frame generation**, both rows together (its level with its type), is
  asked of the next present: a level change on the kind that runs is only
  that present's options, while turning it on or off, or changing the
  kind, makes the swap chain again between two frames. A start with frame
  generation on, or made ready for it — what the launchers do at every
  start with DLSS — can turn it on while playing; ready
  and off it stays dormant: DLSS-G unloaded in Streamline, our own swap
  chain, Reflex off, nothing of it running. Other starts (`victory play
  --no-framegen-ready`, `play-foxhound.ps1 -NoFrameGenReady`, or without
  DLSS) have none of it
  loaded, and the rows' choice then holds for the next start (the log says
  why). Turning it on first holds the textures under 80% of the card's
  memory and waits up to five seconds for that room (or 2 GiB free); a
  card that cannot give it is told so and runs as it did, and the value
  holds for the next start. DLSS gives at most what the card generates (a
  3X asked can land as what it gives), and FSR 3 shows 2X whatever the
  level says; the launchers load frame generation only with DLSS on. See
  [dlss.md](dlss.md#turning-frame-generation-on-and-off-while-playing) for
  the machinery. Experimental FSR 4 (AMD's frame generation with its PC
  upscaler in DLSS's place) changes the type only at the next start: picked,
  or in a run of it, the level goes on with the kind that runs.
- **The DLSS model** is named in every `slDLSSSetOptions` from the next
  upscaling on (`streamline::set_dlss_preset`; Auto names one per DLSS mode:
  M at Performance, L at Ultra Performance, K at the rest); Streamline makes
  its DLSS feature again when the options change. A run without DLSS cannot
  take it: the value holds for the next start.

The members are never written: the game's own settings keep them as they
are (an output index, a frame-rate limit, a UI flag; Restore Defaults
resets them in the menu's working copy as it always did, and the rows do
not read them back).

## The VIctory rows

Five rows of the Display page are VIctory's own: the launcher's console
and picture choices, on members the console build keeps on its Internal
tab, never shown. In the page's order, the Console row ends the Video
section, the two picture rows follow it, and the Upscaler and DLSS Quality
rows make an **Upscaling** section of their own, ahead of the console's
Display rows:

| row | member | values |
|-----|--------|--------|
| Console | `quality` (the video group's quality preset, an enum) | Series X, Series S (Faster) |
| Series X Picture | `1D87D273` (a hidden enum of the graphics settings) | 2560x1440, 1080p to 1440p, 3840x2160 |
| Series S Render Resolution | `1B79FB20` (the enum beside it) | 1280x720 (the game), 1113x626, 960x540, 640x360 (fastest) |
| Upscaler | `074C2278` (a hidden bool of the Display structure) | Auto, Title, DLSS |
| DLSS Quality | `3854FFE5` (the bool beside it) | Quality, Balanced, Performance, Ultra Performance, DLAA (native), Off |

Their values are the launcher's (`VICTORY_MENU_CONSOLE`,
`VICTORY_MENU_RES`, `VICTORY_MENU_S_RES`, `VICTORY_MENU_UPSCALER` and
`VICTORY_MENU_DLSS` in `victory-settings.txt`): the typed choices of
`crates/victory-gpu/src/graphics_choices.rs`, four of them the F1 menu's
too (CONSOLE, SERIES X PICTURE, SERIES S PICTURE and DLSS there). Both
menus show the same values, and a value changed in either is written to
that file, as for the launcher's rows.

The widgets are made as the launcher's rows', with one gate more: the
factory builds enums as dropdowns, so its jump-table entry for them is
aimed at a cave that sends the Console and picture rows' enums to the u32
widget builder and every other enum on to the factory's own enum builder.
The bools go through the bool gate, which with the vtable swap looks its
member up in a table of all the rows' members (`ROW_TABLE` in
`apps/victory/src/pc_settings.rs`). The five members' tabs, and their two
groups', are patched to the Display tab, and their label and description
attributes to keys of VIctory's (see [Text](#text)); the Upscaling
section's header is answered under the key the retail build names. Every
site is checked against the retail build's bytes first, as the rest are,
and a mismatch skips the rows with the one line.

The members are never written. A choice is pending until the menu is left,
and the menu's NO drops it, as the launcher's rows'. Left with the menu,
it is written to `victory-settings.txt`; most of it applies at the next
start — the rows' descriptions say so, and why: the title reads the
console type once, at its start, to choose its renderer, memory heaps and
pools, and the renderer and NVIDIA's Streamline are set up before the
title starts. With `VICTORY_LIVE_RESETS=1` (experimental, see
[Resolution](#resolution) and [Stock Graphics rows](#stock-graphics-rows)),
three things a session takes at once; without it, Series X Picture, DLSS
Quality, Series S Render Resolution and the stock Graphics rows apply at
the next start too, at every output size:

- **Series X Picture**, 2560x1440 or 3840x2160, where the output follows
  the Resolution row live (see [Resolution](#resolution)): the size goes
  into the menu's working copy as a Resolution pick does, written through
  the Resolution row's member, so the menu counts it as a change and its
  apply makes it the output, saved as `resolution=WxH` with it. 1080p to
  1440p changes the scene the title draws — live below 3840x2160 where
  the title's own temporal pass runs (no upscaler), the next start's
  otherwise, as the scene rows' rule below says — and every choice on a
  Series S session is the next start's, where the output does not
  change.
- **DLSS Quality** and **Series S Render Resolution** change the scene
  live where DLSS upscales, and **Series X Picture**'s 1080p to 1440p where
  the title's own temporal pass runs (no upscaler): the scene's scale
  literal and FidelityFX mode — or the temporal scale for the title's own
  path — are written into the image, and the settings' apply makes the
  title reset its device for them same-size, the change detector
  triggered by an outputIndex toggle the title's apply never reads. The
  rule is the same-size reset's: live only while the output is below
  3840x2160 — at 3840x2160 two of three observed same-size resets hung,
  so there the choice is saved for the next start — and DLAA only while
  the output has
  no more pixels than 2560x1440, its full-size scene needing the
  render-target heap's room; DLAA is also refused, next start's as well,
  while FSR 3 frame generation runs, which needs DLSS upscaling. The
  choice is still written to `victory-settings.txt` either way, and the
  log says which ran when it is saved.
- On Series S, **Series S Render Resolution** and **DLSS Quality** are one
  choice: each size is a DLSS mode, and a change of either sets the other
  (1280x720 is Quality's size, and DLSS off leaves it there), as the F1
  menu keeps them. DLAA, which the Series S title cannot run, picked
  while the console was Series X, goes back to Quality at 720 when the
  Console row becomes Series S.

The picture rows are offered under their conditions, as the F1 menu
offers them: Series X Picture only when the Console row is Series X;
Series S Render Resolution only on Series S, and not with the Title
upscaler; DLSS Quality only while DLSS is the upscaler in use. A row
built cannot be hidden after the fact, so one that is not offered is
greyed — the widget's state and its ENABLED and VISIBLE properties are
written, as the title's own get publishes them — and ignores its steps,
logged once (`settings rows: Series X Picture is not offered now, ...`).
A choice made pending in a row whose conditions stop holding before the
menu is left — the Console, upscaler or DLSS mode moved under it — is
refused at the save and the row shows the launcher setting's value
again; DLSS Frame Generation's level is clamped to what the run's frame
generation and driver offer, as the F1 menu's `offered` counts them.

## Stock Graphics rows

The Graphics tab's rows other than the launcher's are the title's own:
confirmed, the game applies them itself, with the device reset that
makes the render targets again for the new settings. The reset is
triggered by the title's settings-change detector (vSync, refreshRate,
tripleBuffered, outputIndex, resolution and graphics fields); 2 of 3
observed resets at a 3840x2160 output hung, both same-size; the hang's
own cause is not identified (the title's settings apply never reads
vSync). #2862 (Marvisak/VIctory) reports an
out-of-memory crash when a stock Graphics change is confirmed
(render-target reconfiguration).

So a stock change never goes through that reset by default. Accept puts
the Graphics section's rows and the Advanced Graphics section's back as
the current settings have them, at every output size, and SetSettings
sees none of their changes. The rows still step in the menu, and a NO
drops the picks as any other. The log says
`settings rows: stock Graphics changes are not applied live
(VICTORY_LIVE_RESETS=1 has them live): ...`, with each field's offset,
old and new value. The video rows (Resolution) and the console's Display
rows go through as before.

What becomes of the change depends on the session:

- With the native output path — every Series X session with the rows —
  it is kept for the next start, in `pc-settings.txt` as
  `stock=<hash>:<type>:<value>,...`: one entry per member, named by the
  hash of its name as the retail build's descriptors hold it, with the
  descriptor's type byte and the member's u32 (a bool's 0 or 1). The menu
  shows what is kept: when Settings opens, the kept entries are written
  into the menu's working copy, so the rows show the values the next start
  applies (this session may still run the old ones). When it is left, every
  kept entry takes the value its row shows, and the members the menu's
  apply found changed join: a kept choice set back to the value the game
  runs is kept at that value, not left stale, and Restore Defaults keeps
  the defaults for the kept members too; a close that changed nothing
  writes nothing. (The apply puts the stock rows back into the copy before
  SetSettings sees them, so at the close the copy shows the game's values:
  VIctory keeps what the copy held before that put-back, and reads the
  copy itself when no apply ran.) A NO drops the menu's changes as any
  other, and the close after it keeps nothing — the kept entries stay as
  they were. At the next start the entries are checked against the
  descriptors of the mapped image — an entry whose hash is no stock
  member's, or whose type is not its member's, is skipped with a warning —
  and the rest are written into every copy the title makes of its settings
  collection, the boot apply's first, before the title makes its device. A
  kept render-scaling value whose scene at the output the session runs at
  would be past 2560x1440 is applied at what fits for that output — the
  rule of the render-scaling row below — logged once at the start, the
  file keeping the value saved; the fit is for the session's output (the
  native output path's size, what the store's stub writes as the copy's
  resolutionFullscreen), never for a copy's own value, and a copy that
  says another is logged against it. The render-scaling row's description
  says both shares then, after its usual sentence: "Saved: 1/1. This
  output runs 2/3: 1/1 applies where its scene has no more pixels than
  2560x1440." The render-scaling row is the only stock member the output
  limits.
  The title applies them with its reset at the start; their descriptions
  say "A change is saved when Settings is left and applies the next time
  the game starts." The file is never cleared — an entry stays even at the
  value the title would default to, since the title's default is never
  seen to compare with — and the title's own settings never hold the stock
  rows' changes. One case is not followed: after the menu's Apply command,
  which puts the copy back without closing the menu, a row stepped and
  then stepped back to the game's value before the menu is left is kept
  at the Apply's value.
- Without the native output path (Series S, the stock output) there is no
  store to write into, so the change is dropped: the rows are read-only,
  and their descriptions say "A change cannot be applied in this
  configuration: the game keeps its current value."
- With `VICTORY_LIVE_RESETS=1` (experimental, off by default; see
  [Switches](#switches)) the stock rows apply live, as the title applies
  them, and nothing is kept: the reset the hang was seen in. At a
  3840x2160 output they are put back there too, unless
  `VICTORY_STOCK_GRAPHICS_4K=1`, logged once.

The render-scaling row (the Advanced Graphics section's `scalingMode`:
the scene's share of the output, 16 values from 1:1 to 5:2) never
reaches SetSettings with a scene of more pixels than 2560x1440, at any
output: such a scene needs the render-target heap past its stock
2199 MB, which is committed at start. A changed value is put back; the
log says `settings rows: render scaling 5/4 is not applied at
2560x1440 output: its scene would be larger than 2560x1440
(render-target heap): 3200x1800`. By that rule alone 1/2 and 2/3 (the
stock) are the only values that fit a 3840x2160 output, and at
2560x1440 every value up to 29/30 does. The value the settings keep can
be too large for the output the Resolution row picks: left as it is (the
row not changed, or its change put back), it is set to the stock 2/3
where 2/3 fits, else to the largest value that fits — the log says
`settings rows: render scaling 1/1 set to 2/3 at 3840x2160 output: 1/1
would be larger than 2560x1440 (render-target heap)`.

## Switches

| variable | effect |
|----------|--------|
| `VICTORY_PC_SETTINGS=0` | turns the whole feature off |
| `VICTORY_FULLSCREEN=1` | the older borderless switch: a popup covering the screen from the start; the Window Mode row is then not followed |
| `VICTORY_TEARING=0` | no tearing presents, whatever the VSync row says |
| `VICTORY_DISPLAY_MODE=WxH` | the display mode reported to the title at start |
| `VICTORY_DISPLAY_REFRESH=<hz>` | an extra refresh rate in the reported mode list and in the Refresh Rate row |
| `VICTORY_STOCK_GRAPHICS_4K=1` | with `VICTORY_LIVE_RESETS=1`: the stock Graphics rows apply at a 3840x2160 output too (the same-size reset's live gate); without it, nothing |
| `VICTORY_LIVE_RESETS=1` | experimental, off by default: the one switch for every live device reset — the Resolution row changes the output live, the scene rows (DLSS Quality, Series S Render Resolution, Series X Picture's 1080p to 1440p) change the scene live, and the stock Graphics rows go through SetSettings as the title applies them (below 3840x2160, and there too with `VICTORY_STOCK_GRAPHICS_4K=1`); the reset hung in game, so without it every one of them is kept for the next start |
