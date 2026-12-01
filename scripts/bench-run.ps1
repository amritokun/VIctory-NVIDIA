# One unattended measurement run: starts the title with the launcher's "Recommande" settings (plus -More), presses
# Enter (the pad's A, through VICTORY_KEYS_FILE) until the intro cinematic shows the world, lets it play for -Seconds,
# ends the title and prints what the run's log says of that window (scripts\bench-summary.py --window). The intro plays
# the same scenes at the same times every run, so two runs compare a setting or a code change on the same pictures.
#   bench-run.ps1 -Name base
#   bench-run.ps1 -Name thin6 -More @{ VICTORY_THIN_THREADS = '6' }
param(
    [Parameter(Mandatory)][string]$Name,
    [hashtable]$More = @{},
    # Lists of scripts\leave-out left out (VICTORY_LEAVE_OUT_FILE): particules, miroirs, ombres ('a,b' for several).
    [string[]]$Leave = @('particules'),
    [int]$Seconds = 180,
    # release, or diag: the diagnostics build (target\diag), whose profiler VICTORY_PROFILE needs.
    [ValidateSet('release', 'diag')][string]$Build = 'release',
    [string]$Exe = 'D:\Games\GTA5\game_scarlett_master.exe',
    [int]$MenuTimeout = 240,
    # More arguments for play-foxhound.ps1, as text (e.g. '-FrameGen -FgType fsr').
    [string]$PlayArgs = '',
    [string]$Dlss = 'off'
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$logs = Join-Path $env:LOCALAPPDATA 'victory\logs'
$keys = Join-Path $env:TEMP 'victory-bench-keys.txt'
Set-Content $keys '' -Encoding ASCII
$Leave = @($Leave | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$files = @($Leave | ForEach-Object { Join-Path $PSScriptRoot "leave-out\$_.txt" })
$all = @{
    VICTORY_PLACED_ORDER = '1'; VICTORY_DSTORAGE_WORKERS = '4'; VICTORY_DSTORAGE_PRIORITY = 'below'
    VICTORY_SSD_MIRROR = 'C:\VIctorySSD\miroir'; VICTORY_SSD_MIRROR_GB = '20'
    VICTORY_LEAVE_OUT = '02384a60fda6f2d0,731a39171b568298'; VICTORY_LEAVE_OUT_FILE = ($files -join ';'); VICTORY_KEYS_FILE = $keys
}
foreach ($k in $More.Keys) { $all[$k] = $More[$k] }
$starter = Join-Path $env:TEMP 'victory-bench-start.ps1'
$lines = @('$more = @{}') + ($all.Keys | ForEach-Object { '$more.' + $_ + " = '" + ($all[$_] -replace "'", "''") + "'" })
$lines += "& '$repo\scripts\play-foxhound.ps1' -Exe '$Exe' -NoFrameGenReady -Fps 30 -Dlss $Dlss -SeriesS -Build $Build $PlayArgs -More `$more"
Set-Content $starter $lines -Encoding UTF8
$began = Get-Date
$shell = Start-Process powershell -WindowStyle Minimized -PassThru -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $starter
$log = $null; $world = $null; $lastKey = $began; $seen = 0; $draws = 0
try {
    while ($true) {
        Start-Sleep -Milliseconds 1500
        $age = ((Get-Date) - $began).TotalSeconds
        if (-not $log) {
            $log = Get-ChildItem (Join-Path $logs '*.log') -Include 'foxhound-*.log', 'victory-nvidia-*.log' -ErrorAction SilentlyContinue | Where-Object { $_.CreationTime -ge $began.AddSeconds(-2) } | Sort-Object CreationTime | Select-Object -Last 1
            if (-not $log -and $age -gt 60) { throw 'no log after 60 s: the title did not start' }
            if (-not $log) { continue }
        }
        if (-not (Get-Process victory -ErrorAction SilentlyContinue) -and $age -gt 20) { throw "the title ended after $([int]$age) s (see $($log.FullName))" }
        # The log's new lines: the draws of the last 5 seconds say whether the world is on screen.
        $stream = [IO.File]::Open($log.FullName, 'Open', 'Read', 'ReadWrite')
        try { $null = $stream.Seek($seen, 'Begin'); $reader = New-Object IO.StreamReader $stream; $text = $reader.ReadToEnd(); $seen = $stream.Position } finally { $stream.Dispose() }
        foreach ($m in [regex]::Matches($text, '(\d+) draws/frame')) { $draws = [int]$m.Groups[1].Value }
        if (-not $world) {
            if ($draws -ge 200) { $world = Get-Date; Write-Host ("world after {0:N0} s" -f $age) }
            elseif ($age -gt $MenuTimeout) { throw "no world after $MenuTimeout s" }
            elseif ($age -gt 20 -and ((Get-Date) - $lastKey).TotalSeconds -ge 3) { Add-Content $keys 'Enter' -Encoding ASCII; $lastKey = Get-Date }
        } elseif (((Get-Date) - $world).TotalSeconds -ge $Seconds + 8) { break }
    }
} finally {
    Get-Process victory -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Seconds 2
    if ($shell -and -not $shell.HasExited) { $shell | Stop-Process -Force -ErrorAction SilentlyContinue }
}
$env:PYTHONUTF8 = '1'
& python -I (Join-Path $PSScriptRoot 'bench-summary.py') --window $Seconds --label $Name --csv (Join-Path $logs 'bench-results.csv') $log.FullName
