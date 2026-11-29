# Plays the same start several times, one variant each (extra `--set` switches), for a fixed time,
# closes the game's window (a clean end, as when you close it), then compares the runs with bench.py.
#
#   powershell -ExecutionPolicy Bypass -File scripts\bench-run.ps1 -Exe <victory.exe> -Game <game_scarlett_master.exe> `
#       -Minutes 8 -Variants 'base=', 'helper=VICTORY_HELPER_PRIORITY=on', 'both=VICTORY_HELPER_PRIORITY=on VICTORY_SUBMIT_PRIORITY=2'
#
# A variant is `name=SWITCH=VALUE SWITCH=VALUE ...` (empty after the first `=`: none). Each one may be given
# its own exe as `name@C:\path\victory.exe=...`. -Play holds the start's options shared by all.
# The first start of an exe may restart itself once (warm-up): the time counts from the newest victory.exe.
# What the player does is up to them: the script only starts, times and closes. Same route each time.
param(
    [Parameter(Mandatory)] [string]$Exe,
    [Parameter(Mandatory)] [string]$Game,
    [Parameter(Mandatory)] [string[]]$Variants,
    [double]$Minutes = 8,
    [string]$Play = '--series-s --dlss quality --framegen 2',
    [int]$Pause = 20
)
$ErrorActionPreference = 'Stop'
$logs = Join-Path $env:LOCALAPPDATA 'victory\logs'
$bench = Join-Path $PSScriptRoot 'bench.py'
if (Get-Process victory -ErrorAction SilentlyContinue) { throw 'victory.exe is already running. Close it first.' }

function Get-Newest { Get-Process victory -ErrorAction SilentlyContinue | Sort-Object StartTime -Descending | Select-Object -First 1 }

$runs = @()
foreach ($v in $Variants) {
    $name, $switches = $v -split '=', 2
    $exeOf = $Exe
    if ($name -like '*@*') { $name, $exeOf = $name -split '@', 2 }
    if (-not (Test-Path $exeOf)) { throw "no exe at $exeOf" }
    $argv = @('play', $Game) + ($Play -split ' ' | Where-Object { $_ })
    foreach ($s in ($switches -split ' ' | Where-Object { $_ })) { $argv += @('--set', $s) }
    $began = Get-Date
    Write-Host "=== $name : $exeOf $($argv -join ' ')"
    Start-Process -FilePath $exeOf -ArgumentList ($argv | ForEach-Object { if ($_ -match '\s') { "`"$_`"" } else { $_ } }) -WorkingDirectory (Split-Path $exeOf)
    # Timed from the newest victory.exe, so that a warm-up restart starts the clock again.
    $gone = 0
    while ($true) {
        Start-Sleep -Seconds 5
        $p = Get-Newest
        if (-not $p) {
            # Between the warm-up's end and its restart (it sleeps 3 s), or the game ended: wait a little.
            if (++$gone -ge 6) { Write-Host "  the game ended by itself"; break }
            continue
        }
        $gone = 0
        if (((Get-Date) - $p.StartTime).TotalMinutes -ge $Minutes) {
            Write-Host "  $Minutes min: closing the window"
            Get-Process victory -ErrorAction SilentlyContinue | ForEach-Object { [void]$_.CloseMainWindow() }
            if (-not ($p.WaitForExit(60000))) { Write-Host '  not closed after 60 s: stopped'; Stop-Process -Name victory -Force }
            break
        }
    }
    Start-Sleep -Seconds 2
    # The run's log: the newest one written since this variant began (the warm-up's is older).
    $log = Get-ChildItem $logs -Filter 'victory-nvidia-play-*.log' | Where-Object { $_.LastWriteTime -ge $began } |
        Sort-Object CreationTime -Descending | Select-Object -First 1
    if ($log) { $runs += [pscustomobject]@{ Name = $name; Log = $log.FullName } ; Write-Host "  log: $($log.Name)" }
    else { Write-Host '  no log found' }
    if ($v -ne $Variants[-1]) { Start-Sleep -Seconds $Pause }
}

Write-Host ''
$runs | ForEach-Object { Write-Host ("{0,-16} {1}" -f $_.Name, (Split-Path $_.Log -Leaf)) }
Write-Host ''
& python -I $bench ($runs | ForEach-Object { $_.Log })
