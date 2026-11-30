# keymap-overlay

A tiny always-on-top card that shows the button-to-key mapping you actually run, so the
title's own Xbox glyph hints stop lying at you.

`bindings.ini` changes which key presses the pad; it cannot change the glyphs the title
draws. Once you move `X` from `Space` to `G`, or `LB` from `Tab` to `Q`, every on-screen
prompt still names the old button, and the only way to remember is to keep the ini open on
a second monitor. This puts that table on top of the game instead.

Nothing about the game is involved: one WinForms window, drawn with `TextRenderer`, reading
nothing but its own two files.

## Build

`build.cmd`, or by hand:

```
%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe /nologo /codepage:65001 ^
  /target:winexe /win32manifest:app.manifest ^
  /r:System.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll ^
  /out:keymap-overlay.exe overlay.cs
```

`csc.exe` ships with the .NET Framework 4.x that every Windows 10/11 install already has, so
there is nothing to download, no NuGet, no Rust toolchain, no elevation. The `/codepage:65001`
matters: without it `csc` reads the source as the ANSI code page and any non-ASCII default
labels come out as mojibake.

## Run

```
start "" keymap-overlay.exe --watch=game_scarlett_master.exe
victory.exe play "<path>\game_scarlett_master.exe" --res 1440 --dlss quality ...
```

or from a launcher:

```bat
if exist "%GAME%keymap-overlay.exe" start "" "%GAME%keymap-overlay.exe" --watch=game_scarlett_master.exe
victory.exe play "%GAME%game_scarlett_master.exe" %ARGS%
taskkill /f /im keymap-overlay.exe >nul 2>&1
```

`--watch=` takes either a bare name or a file name with `.exe`; the extension is stripped.
The window polls every 2 s and closes itself once the process has been absent for two
consecutive polls, so a launcher that starts it before the game does not leave it behind
after a crash. `taskkill` in the launcher is belt and braces for the case where the game
never starts at all.

## On screen

- Left-drag the card to move it. The position is written to `keymap-overlay.ini` on release,
  next to the `.exe`, and restored next time.
- Mouse wheel, or the right-click menu, changes the opacity in 5% steps between 30% and
  100%. Also written to the same `.ini`.
- `opacity`, `x` and `y` in the `.ini` are the whole file; anything missing is recomputed
  from the virtual screen, and an `x`/`y` that would land off-screen is clamped back.
- The window is `WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE` and `ShowWithoutActivation`, so it
  never takes focus from the game and never appears in Alt-Tab. It is not click-through:
  a click on the card is a click on the card, so park it where you do not aim.

## The table

With nothing beside the `.exe` the card shows a built-in English table (18 rows) for the
GTA V-shaped layout this tool was written against.

Put `keymap-overlay.labels.txt` next to the `.exe` to replace it without rebuilding. The
file is read as UTF-8, one row per line:

```
<what you press> | <what it does>
```

Lines starting with `#` and blank lines are ignored, and spaces around `|` are trimmed.
Five keys are special and do not become rows:

| line | what it sets |
|---|---|
| `note` | the green footer notes under the table, one line each, any number |
| `title` | the yellow title |
| `footer` | the grey footer; `{0}` is replaced by the opacity percentage |
| `menu-opacity` | the prefix of the right-click opacity items |
| `menu-close` | the right-click close item |

Widths, row heights and the card size are measured from the strings with
`TextRenderer.MeasureText`, so a translation that is longer only makes the card wider, and
a labels file with four rows makes a four-row card. Where `Rows` and `Notes` used to be
hard-coded at the top of `overlay.cs` there are now `DefaultRows` / `DefaultNotes`; edit
those if you would rather ship a different built-in table.

## Scope and licence

Text only: no game files, no screenshots, no assets. The files here are covered by the
repository's GPL-3.0 like everything else in the tree.
