# VIctory benchmark tools

These scripts compare `victory play` sessions on Windows. They use PowerShell and Python 3.10 or later. Keep the game executable, logs and CSV captures outside the repository.

## Compare existing sessions

```powershell
python -I scripts/bench.py --last 2
python -I scripts/bench.py 'C:\Bench\baseline.log' 'C:\Bench\variant.log'
python -I scripts/bench.py --self-test
```

`--last` selects the newest logs in `%LOCALAPPDATA%\victory\logs`. The table reports FPS, submit-thread time, VRAM use and errors when those fields are present. The parser supports the v2026.11.29.01 log format and the earlier formats covered by its self-test.

## Run two variants

```powershell
$victory = 'C:\Bench\victory.exe'
$game = 'C:\Game\game.exe'
.\scripts\bench-run.ps1 -Exe $victory -Game $game -Minutes 8 -Variants 'baseline=', 'helpers=VICTORY_HELPER_PRIORITY=on'
```

The script starts, times and closes each session, then compares the logs. Load the same save and follow the same route for each variant. Use `-Play` to set the launch options shared by all variants. Close existing VIctory sessions before starting.

## Sample process memory

Run `.\scripts\mem-watch.ps1` in a separate PowerShell window before starting the game. The script samples private memory, working set and free system RAM every five seconds. It writes a CSV under `%LOCALAPPDATA%\victory\logs` and stops about thirty seconds after the last VIctory process exits.
