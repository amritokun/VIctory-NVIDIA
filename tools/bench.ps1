# Unattended test runs of victory.exe, one variant after another, with no one at the keyboard. For each run
# it starts the game, presses Enter until the saved game is loaded (Continue), plays a fixed route through
# VICTORY_KEYS_FILE (keys the layer presses with or without focus), closes the game cleanly
# (WM_SYSCOMMAND/SC_CLOSE, what the window's X sends) and writes the medians from the log to bench\results.csv
# beside this script's working folder. docs/victory-probe.md has the background.
#
#   .\tools\bench.ps1 -Game D:\game                                    # the default build once
#   .\tools\bench.ps1 -Game D:\game -Variants default,'res0=VICTORY_RESIDENCY_PRIORITY=0' -Repeats 2
#   .\tools\bench.ps1 -Game D:\game -Variants 'base','pr1771@victory-pr1771.exe' -Clock 12:00
#   .\tools\bench.ps1 -Game D:\game -WarmupSec 60 -IdleSec 60 -WalkSec 30   # a short check run
#
# A variant is 'name[@exe][=VAR=VALUE;VAR2=VALUE2]': switches given as --set, and an exe in the game folder
# (or a full path) in place of -Exe. 'default' has neither.
# Route: warm-up standing still (not measured), standing still turning the camera (right stick: L),
# walking a short loop (left stick: W, with turns). A real gamepad connected leaves the keyboard's
# sticks out (its buttons still pass), so the walk only moves with no gamepad plugged in.
# -Clock HH:MM holds the world clock once the world is loaded (tools/victory-probe; its `find clock` must
# have found the clock in this copy first): the time of day changes the frame rate a lot.
param(
    [string[]]$Variants = @('default'),
    [ValidateRange(1, 20)]
    [int]$Repeats = 1,
    [ValidateRange(0, 3600)]
    [int]$WarmupSec = 120,
    [ValidateRange(10, 3600)]
    [int]$IdleSec = 180,
    [ValidateRange(0, 3600)]
    [int]$WalkSec = 120,
    [ValidateRange(30, 900)]
    [int]$MaxLoadSec = 240,
    [string]$Exe = '',
    [string]$Game = '',
    [string[]]$Options = @('--res', '1080to1440', '--dlss', 'balanced', '--no-framegen-ready'),
    [switch]$NoScreenshot,
    # HH:MM: once the world is loaded, the world clock is set to it and held there (victory-probe hold), so
    # every run sees the same light; the time of day moves the frame rate a lot.
    [string]$Clock = '',
    [string]$Probe = ''
)
$ErrorActionPreference = 'Stop'
if (-not $Game) {
    if (Test-Path (Join-Path (Get-Location) 'victory.exe')) { $Game = (Get-Location).Path } else { throw 'give -Game <the folder with victory.exe and the title>' }
}
if ($Clock -and -not $Probe) {
    $Probe = Join-Path (Split-Path -Parent $PSScriptRoot) 'target\release\victory-probe.exe'
    if (-not (Test-Path $Probe)) { throw "no ${Probe}: cargo build --release -p victory-probe, or give -Probe" }
}
$root = Join-Path (Get-Location) 'bench'
$null = New-Item -ItemType Directory -Force $root
$logs = Join-Path $env:LOCALAPPDATA 'victory\logs'
$title = Join-Path $Game 'game_scarlett_master.exe'
if (-not $Exe) { $Exe = Join-Path $Game 'victory.exe' }
foreach ($f in $Exe, $title) { if (-not (Test-Path $f)) { throw "no $f" } }

Add-Type -Namespace Bench -Name Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr hWnd, uint msg, System.IntPtr w, System.IntPtr l);
[DllImport("user32.dll")] public static extern bool GetWindowRect(System.IntPtr hWnd, out RECT r);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(System.IntPtr hWnd);
[DllImport("user32.dll")] public static extern bool IsIconic(System.IntPtr hWnd);
public struct RECT { public int Left, Top, Right, Bottom; }
'@
Add-Type -AssemblyName System.Drawing

function Get-Game { @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -like 'victory*' }) }
function Get-GameWindow {
    foreach ($p in Get-Game) { $p.Refresh(); if ($p.MainWindowHandle -ne [IntPtr]::Zero) { return $p.MainWindowHandle } }
    [IntPtr]::Zero
}
function Get-NewestLog([datetime]$since) {
    Get-ChildItem $logs -Filter 'victory-nvidia-play-*.log' | Where-Object { $_.CreationTime -ge $since.AddSeconds(-2) } |
        Sort-Object CreationTime -Descending | Select-Object -First 1
}
# A key held by the layer: '<key> [<hold s> [<after s>]]' appended to the keys file.
function Send-Key([string]$keys, [string]$key, [double]$hold = 0.2, [double]$after = 0) {
    Add-Content -Path $keys -Value ('{0} {1} {2}' -f $key, $hold.ToString([cultureinfo]::InvariantCulture), $after.ToString([cultureinfo]::InvariantCulture))
}
function Start-Game([string]$keys, [string[]]$sets, [string]$exe) {
    $argv = @('play', $title) + $Options
    foreach ($s in @("VICTORY_KEYS_FILE=$keys") + @($sets | Where-Object { $_ })) { $argv += '--set', $s }
    Start-Process -FilePath $exe -ArgumentList $argv -WorkingDirectory $Game -PassThru
}
# The window's X: the title suspends and ends ("window closed" in the log). WM_CLOSE is not enough.
function Close-Game([int]$waitSec = 60) {
    $hwnd = Get-GameWindow
    if ($hwnd -ne [IntPtr]::Zero) { [void][Bench.Win]::PostMessage($hwnd, 0x0112, [IntPtr]0xF060, [IntPtr]::Zero) }
    $until = (Get-Date).AddSeconds($waitSec)
    while ((Get-Game).Count -and (Get-Date) -lt $until) { Start-Sleep 1 }
    $left = Get-Game
    foreach ($p in $left) { $p | Stop-Process -Force }
    return -not $left.Count
}
function Save-Screenshot([string]$path) {
    $hwnd = Get-GameWindow
    if ($hwnd -eq [IntPtr]::Zero -or [Bench.Win]::IsIconic($hwnd)) { return }
    [void][Bench.Win]::SetForegroundWindow($hwnd)
    Start-Sleep -Milliseconds 400
    $r = New-Object Bench.Win+RECT
    [void][Bench.Win]::GetWindowRect($hwnd, [ref]$r)
    $w = $r.Right - $r.Left; $h = $r.Bottom - $r.Top
    if ($w -le 0 -or $h -le 0) { return }
    $bmp = New-Object System.Drawing.Bitmap $w, $h
    $g = [System.Drawing.Graphics]::FromImage($bmp)
    $g.CopyFromScreen($r.Left, $r.Top, 0, 0, $bmp.Size)
    $bmp.Save($path, [System.Drawing.Imaging.ImageFormat]::Png)
    $g.Dispose(); $bmp.Dispose()
}
# The world is there when two fps lines in a row draw more than 1,500 a frame (menus draw tens).
function Test-World([string]$log) {
    $draws = Get-Content $log -Tail 600 | Select-String 'victory_gpu::host: [\d.]+ fps.*?(\d+) draws/frame' |
        ForEach-Object { [int]$_.Matches[0].Groups[1].Value } | Select-Object -Last 2
    $draws.Count -eq 2 -and ($draws | Where-Object { $_ -gt 1500 }).Count -eq 2
}
function Get-Median($a) { $s = @($a | Sort-Object); if (-not $s.Count) { return $null }; $s[[int]($s.Count / 2)] }
# Medians of the fps lines and the room lines between two UTC times.
function Measure-Log([string]$log, [datetime]$from, [datetime]$to) {
    $over = $null; $rows = @(); $refused = 0; $warns = 0
    foreach ($line in Get-Content $log) {
        $sp = $line.IndexOf(' '); if ($sp -lt 20) { continue }
        $ts = [datetime]::MinValue
        if (-not [datetime]::TryParse($line.Substring(0, $sp), [cultureinfo]::InvariantCulture, [Globalization.DateTimeStyles]::AdjustToUniversal, [ref]$ts)) { continue }
        if ($ts -lt $from -or $ts -gt $to) { continue }
        if ($line -match "texture queue's room: (\d+) MB in use.*?budget of (\d+) MB") { $over = [int]$Matches[1] - [int]$Matches[2] }
        elseif ($line -match 'victory_gpu::host: ([\d.]+) fps, [\d.]+ ms/frame \(([\d.]+) preparing.*?; ([\d.]+) on the GPU.*?(\d+) draws/frame, dropped (\d+) without') {
            $rows += [pscustomobject]@{ fps = [double]$Matches[1]; cpu = [double]$Matches[2]; gpu = [double]$Matches[3]; draws = [int]$Matches[4]; dropped = [int]$Matches[5]; over = $over }
        }
        elseif ($line -match 'first-upload room decisions: \d+ allowed.*?(\d+) at the whole-card budget') { $refused += [int]$Matches[1] }
        elseif ($line -match 'Exceeded VRAM budget') { $warns++ }
    }
    $o = @($rows | Where-Object { $null -ne $_.over } | ForEach-Object over)
    [pscustomobject]@{
        lines = $rows.Count; fps = Get-Median $rows.fps; fps_p10 = if ($rows.Count) { (@($rows.fps | Sort-Object))[[int]($rows.Count / 10)] } else { $null }
        cpu_ms = Get-Median $rows.cpu; gpu_ms = Get-Median $rows.gpu; dropped = Get-Median $rows.dropped
        over_mb = Get-Median $o; over_max_mb = if ($o.Count) { ($o | Measure-Object -Maximum).Maximum } else { $null }
        refused = $refused; dlss_warns = $warns
    }
}

if ((Get-Game).Count) { throw 'victory.exe is running already: close the game first' }
$csv = Join-Path $root 'results.csv'
$results = @()
foreach ($rep in 1..$Repeats) {
    foreach ($spec in $Variants) {
        $head, $setText = $spec -split '=', 2
        $name, $exeName = $head -split '@', 2
        $runExe = if ($exeName) { if (Split-Path $exeName -IsAbsolute) { $exeName } else { Join-Path $Game $exeName } } else { $Exe }
        if (-not (Test-Path $runExe)) { Write-Host "no ${runExe}: $name skipped" -ForegroundColor Red; continue }
        $sets = @(if ($setText) { $setText -split ';' | Where-Object { $_ } })
        $stamp = Get-Date -Format 'yyyyMMdd-HHmmss'
        $dir = Join-Path $root "$stamp-$name-$rep"; $null = New-Item -ItemType Directory -Force $dir
        $keys = Join-Path $dir 'keys.txt'; Set-Content -Path $keys -Value '' -NoNewline
        Write-Host "`n=== $name (run $rep of $Repeats) $(Get-Date -Format HH:mm:ss) sets: $($sets -join ' ')" -ForegroundColor Cyan
        $note = ''
        $since = Get-Date
        $proc = Start-Game $keys $sets $runExe
        # Load: Enter every 3 s (skips the intro, then Continue and any prompt) until the world draws.
        $log = $null; $world = $false; $relaunched = $false
        $until = (Get-Date).AddSeconds($MaxLoadSec)
        Start-Sleep 12
        while ((Get-Date) -lt $until) {
            $log = (Get-NewestLog $since).FullName
            if ($log -and (Test-World $log)) { $world = $true; break }
            if (-not (Get-Game).Count) {
                # The first start of a new build ends and starts itself again after its warm-up, without
                # our switches: let it, close that one, and start again (warmed up now).
                Start-Sleep 8
                if ((Get-Game).Count -and -not $relaunched) {
                    Write-Host 'warm-up restart seen: starting again with the switches' -ForegroundColor Yellow
                    Start-Sleep 15; [void](Close-Game 30)
                    $since = Get-Date; Set-Content -Path $keys -Value '' -NoNewline
                    $proc = Start-Game $keys $sets $runExe; $relaunched = $true; Start-Sleep 12; continue
                }
                if (-not (Get-Game).Count) { $note = 'ended while loading'; break }
            }
            Send-Key $keys 'Enter'
            Start-Sleep 3
        }
        if (-not $world) {
            if (-not $note) { $note = 'world not reached' }
            Write-Host $note -ForegroundColor Red
            [void](Close-Game 30)
            $results += [pscustomobject]@{ when = $stamp; variant = $name; run = $rep; note = $note; log = (Split-Path -Leaf "$log") }
            continue
        }
        Write-Host "world loaded $(Get-Date -Format HH:mm:ss); warm-up $WarmupSec s" -ForegroundColor Green
        $holder = $null
        if ($Clock) {
            $holder = Start-Process -FilePath $Probe -ArgumentList 'hold', $Clock -WindowStyle Hidden -PassThru `
                -RedirectStandardOutput (Join-Path $dir 'clock.txt') -RedirectStandardError (Join-Path $dir 'clock-err.txt')
        }
        Start-Sleep $WarmupSec
        # Standing still, the camera turning slowly to the right.
        $idleFrom = (Get-Date).ToUniversalTime()
        $idleEnd = (Get-Date).AddSeconds($IdleSec); $shot = $false
        while ((Get-Date) -lt $idleEnd) {
            Send-Key $keys 'L' 1.0
            if (-not $shot -and -not $NoScreenshot -and (Get-Date) -gt $idleEnd.AddSeconds(-$IdleSec / 2)) {
                try { Save-Screenshot (Join-Path $dir 'idle.png') } catch { }
                $shot = $true
            }
            Start-Sleep 10
            if (-not (Get-Game).Count) { $note = 'ended while measuring'; break }
        }
        $idleTo = (Get-Date).ToUniversalTime()
        # Walking a short loop: ahead, a turn, ahead, a turn back.
        $walkFrom = (Get-Date).ToUniversalTime()
        $walkEnd = (Get-Date).AddSeconds($WalkSec)
        while ($WalkSec -gt 0 -and -not $note -and (Get-Date) -lt $walkEnd) {
            Send-Key $keys 'W' 4; Start-Sleep 4.2
            Send-Key $keys 'L' 0.8; Start-Sleep 1
            Send-Key $keys 'W' 4; Start-Sleep 4.2
            Send-Key $keys 'J' 0.8; Start-Sleep 1
            if (-not (Get-Game).Count) { $note = 'ended while walking'; break }
        }
        $walkTo = (Get-Date).ToUniversalTime()
        if (-not $NoScreenshot -and -not $note) { try { Save-Screenshot (Join-Path $dir 'walk.png') } catch { } }
        $clean = Close-Game 60
        if ($holder -and -not $holder.HasExited) { $holder | Stop-Process -Force }
        Start-Sleep 2
        $endedClean = [bool](Select-String -Path $log -Pattern 'window closed: suspending the title' -Quiet)
        if (-not $clean) { $note = ($note + ' killed after 60 s').Trim() }
        $idle = Measure-Log $log $idleFrom $idleTo
        $walk = Measure-Log $log $walkFrom $walkTo
        $row = [pscustomobject]@{
            when = $stamp; variant = $name; run = $rep; exe = (Split-Path -Leaf $runExe); sets = ((@($sets) + @(if ($Clock) { "clock=$Clock" })) -join ' ').Trim()
            idle_fps = $idle.fps; idle_p10 = $idle.fps_p10; idle_cpu = $idle.cpu_ms; idle_gpu = $idle.gpu_ms; idle_over_mb = $idle.over_mb; idle_over_max = $idle.over_max_mb; idle_dropped = $idle.dropped
            walk_fps = $walk.fps; walk_p10 = $walk.fps_p10; walk_cpu = $walk.cpu_ms; walk_gpu = $walk.gpu_ms; walk_over_mb = $walk.over_mb; walk_over_max = $walk.over_max_mb
            refused = $idle.refused + $walk.refused; dlss_warns = $idle.dlss_warns + $walk.dlss_warns
            clean_end = $endedClean; note = $note; log = (Split-Path -Leaf $log)
        }
        $results += $row
        $row | Export-Csv -Path $csv -Append -NoTypeInformation -Encoding UTF8
        $row | Format-List | Out-String | Write-Host
    }
}
Write-Host "`nResults (also in $csv):" -ForegroundColor Green
$results | Format-Table variant, run, idle_fps, idle_cpu, idle_gpu, idle_over_mb, walk_fps, walk_gpu, refused, clean_end, note -AutoSize | Out-String | Write-Host
