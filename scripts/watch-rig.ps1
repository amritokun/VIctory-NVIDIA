# Live performance watch for a VIctory run, in a window of its own (play-rig.ps1 -Watch opens it), read-only:
# the newest play log in %LOCALAPPDATA%\victory\logs, Windows' commit, the game's processes, nvidia-smi. It waits
# for victory.exe, reports every -ReportEvery seconds (rendered fps, stalls, memory, GPU), alerts at once on low
# commit, out-of-memory, errors in the log, stalls and GPU heat, and ends with a line for the whole run.
#
#   .\scripts\watch-rig.ps1                    until the game ends
#   .\scripts\watch-rig.ps1 -ReportEvery 30
#   .\scripts\watch-rig.ps1 -MaxMinutes 29 -StateFile x.json   bounded; a later start with the same file carries on
#
# Nothing it does touches the game: it reads files and counters, at below-normal priority, every 5 s.
# Windows PowerShell 5.1 or PowerShell 7. ASCII only.
param([string]$StateFile = '', [int]$ReportEvery = 60, [int]$MaxMinutes = 0, [long]$StatusOffset = 0)
$ErrorActionPreference = 'SilentlyContinue'
. (Join-Path $PSScriptRoot 'victory-protocol.ps1')
. (Join-Path $PSScriptRoot 'victory-i18n.ps1')
try { (Get-Process -Id $PID).PriorityClass = 'BelowNormal' } catch { }
$vhome = if ($env:VICTORY_HOME) { $env:VICTORY_HOME } else { Join-Path $env:LOCALAPPDATA 'victory' }
$logsDir = Join-Path $vhome 'logs'
$cacheDir = if ($env:VICTORY_CACHE_DIR) { $env:VICTORY_CACHE_DIR } else { Join-Path $vhome 'cache' }
$inv = [Globalization.CultureInfo]::InvariantCulture
# Plain lines when the output is piped (a log, another program); coloured alerts in a console.
function Emit([string]$s, [ConsoleColor]$Color = [ConsoleColor]::Gray) {
    $line = '{0:HH:mm:ss} {1}' -f (Get-Date), $s
    if ([Console]::IsOutputRedirected) { [Console]::Out.WriteLine($line); [Console]::Out.Flush() }
    else { Write-Host $line -ForegroundColor $Color }
}

$s = $null
if ($StateFile -and (Test-Path -LiteralPath $StateFile)) { try { $s = Get-Content -LiteralPath $StateFile -Raw | ConvertFrom-Json } catch { } }
$fresh = -not $s
if ($fresh) {
    $s = [pscustomobject]@{ Since = (Get-Date).AddMinutes(-2).ToString('o'); Log = ''; Offset = 0; Fps = @(); Stalls = 0; MinCommitMB = 999999
        PeakVramMB = 0; PeakGameMB = 0; MaxTempC = 0; Errors = 0; Oom = 0; Pressure = 0; GameSeen = $false; Suspended = $false; Logs = 0; FgOn = '' }
}
if ($s.PSObject.Properties['StatusOffset']) { $StatusOffset = $s.StatusOffset }
else { $s | Add-Member -NotePropertyName StatusOffset -NotePropertyValue $StatusOffset }
$fps = New-Object System.Collections.Generic.List[double]; foreach ($v in @($s.Fps)) { if ($null -ne $v) { $fps.Add([double]$v) } }
$since = [datetime]::Parse($s.Since, $inv, [Globalization.DateTimeStyles]::RoundtripKind)
$lastAlert = @{}
function Alert([string]$kind, [string]$text, [int]$every = 120) {
    $now = Get-Date
    if (-not $lastAlert.ContainsKey($kind) -or ($now - $lastAlert[$kind]).TotalSeconds -ge $every) { $lastAlert[$kind] = $now; Emit (Get-VictoryMessage watch-alert @{ text = $text }) Yellow }
}
function Save {
    $s.Fps = @($fps | Select-Object -Last 20000)
    $s.StatusOffset = $StatusOffset
    if ($StateFile) { $s | ConvertTo-Json -Depth 3 -Compress | Set-Content -LiteralPath $StateFile -Encoding UTF8 }
}
function Pct($list, [double]$q) { $a = @($list | Sort-Object); if (-not $a.Count) { return $null }; $a[[math]::Min($a.Count - 1, [math]::Floor($q * $a.Count))] }
function CacheMB { [math]::Round(((Get-ChildItem $cacheDir -Recurse -File -ErrorAction SilentlyContinue | Measure-Object Length -Sum).Sum) / 1MB) }

if ($fresh) { Emit (Get-VictoryMessage watch-waiting) } else { Emit (Get-VictoryMessage watch-resumed) }
$deadline = if ($MaxMinutes -gt 0) { (Get-Date).AddMinutes($MaxMinutes) } else { [datetime]::MaxValue }
$lastReport = Get-Date
$win = New-Object System.Collections.Generic.List[double]     # in-game fps windows since the last report
$gpuUtil = New-Object System.Collections.Generic.List[double]
$cpuPct = New-Object System.Collections.Generic.List[double]
$cmdOf = @{}; $prevCpu = $null; $prevAt = $null; $goneSince = $null; $wasPreloading = $false; $preloadAt = $null; $preloadCache = 0
$lowRun = 0; $partial = ''; $logMovedAt = $null; $notResponding = 0
$logical = [Environment]::ProcessorCount
$statusPreload = @{}
$statusLog = $null
$statusPath = $env:VICTORY_STATUS_FILE

while ((Get-Date) -lt $deadline) {
    # --- processes
    $procs = @(Get-Process victory -ErrorAction SilentlyContinue)
    foreach ($p in $procs) { if (-not $cmdOf.ContainsKey($p.Id)) { $cmdOf[$p.Id] = [string](Get-CimInstance Win32_Process -Filter "ProcessId=$($p.Id)").CommandLine } }
    foreach ($record in (Read-VictoryStatus $statusPath ([ref]$StatusOffset))) {
        if ($record.event -eq 'log_path') { $statusLog = $record.path }
        if ($record.command -eq 'preload') {
            if ($record.event -eq 'start') { $statusPreload[[int]$record.pid] = $true }
            if ($record.event -eq 'result') { $statusPreload[[int]$record.pid] = $false }
        }
    }
    $preloading = @($procs | Where-Object {
        if ($statusPreload.ContainsKey($_.Id)) { $statusPreload[$_.Id] } else { $cmdOf[$_.Id] -match '\spreload\s' }
    }).Count -gt 0
    if ($procs.Count) {
        if (-not $s.GameSeen) { $s.GameSeen = $true; Emit (Get-VictoryMessage watch-started @{pids = (($procs | ForEach-Object Id) -join ', ')}) }
        $goneSince = $null
    } elseif ($s.GameSeen) {
        if (-not $goneSince) { $goneSince = Get-Date }
        elseif (((Get-Date) - $goneSince).TotalSeconds -ge 40) {
            # The end: one line with the whole run.
            $crash = ''
            if ($s.Log -match '-(\d+)\.log$') {
                $procId = $Matches[1]
                foreach ($f in Get-ChildItem (Join-Path $vhome 'data\*\crashes.log')) {
                    $t = Get-Content -LiteralPath $f.FullName
                    for ($i = 0; $i -lt $t.Count - 1; $i++) { if ($t[$i] -match "^unix time \d+, process $procId\s*$") { $crash = $t[$i + 1] } }
                }
            }
            $how = if ($crash) { (Get-VictoryMessage watch-crashed @{reason = $crash}) } elseif ($s.Suspended) { (Get-VictoryMessage watch-closed) } else { (Get-VictoryMessage watch-closed-unexpectedly) }
            $med = Pct $fps 0.5; $low = Pct $fps 0.05
            Emit (Get-VictoryMessage watch-ended @{
                result = $how; seconds = $fps.Count; median = $(if ($null -ne $med) { '{0:N1}' -f $med } else { '-' })
                low = $(if ($null -ne $low) { '{0:N1}' -f $low } else { '-' }); stalls = $s.Stalls
                commit = ('{0:N1}' -f ($s.MinCommitMB / 1024)); ram = ('{0:N1}' -f ($s.PeakGameMB / 1024))
                vram = ('{0:N1}' -f ($s.PeakVramMB / 1024)); temp = $s.MaxTempC
                errors = $s.Errors; oom = $s.Oom; pressure = $s.Pressure; logs = $s.Logs
            }) Cyan
            if ($StateFile) { Remove-Item -LiteralPath $StateFile -ErrorAction SilentlyContinue }
            exit 0
        }
    }
    if ($preloading -and -not $wasPreloading) { $preloadAt = Get-Date; $preloadCache = CacheMB; Emit (Get-VictoryMessage watch-preload-start @{cache = $preloadCache}) }
    if (-not $preloading -and $wasPreloading) { Emit (Get-VictoryMessage watch-preload-end @{minutes = ('{0:N1}' -f ((Get-Date) - $preloadAt).TotalMinutes); cache = (CacheMB)}) }
    $wasPreloading = $preloading

    # --- the newest play log since the watch began
    $newest = if ($statusLog) { Get-Item -LiteralPath $statusLog } else {
        Get-ChildItem $logsDir -Filter 'victory-nvidia-play-*.log' | Where-Object { $_.LastWriteTime -ge $since } | Sort-Object LastWriteTime | Select-Object -Last 1
    }
    if ($newest -and $newest.FullName -ne $s.Log) {
        if ($s.Log) { Emit (Get-VictoryMessage watch-new-log @{name = $newest.Name}) }
        $s.Log = $newest.FullName; $s.Offset = 0; $s.Logs++; $partial = ''; $s.Suspended = $false
        $head = Get-Content -LiteralPath $newest.FullName -TotalCount 1
        if ($head -match 'VICTORY_MENU_FRAMEGEN=(\d)') { $s.FgOn = $Matches[1] }
    }
    if ($s.Log -and (Test-Path -LiteralPath $s.Log)) {
        try {
            $fs = [IO.File]::Open($s.Log, 'Open', 'Read', 'ReadWrite')
            if ($fs.Length -gt $s.Offset) { $logMovedAt = Get-Date }
            if ($fs.Length -gt $s.Offset) {
                [void]$fs.Seek([int64]$s.Offset, 'Begin')
                $sr = New-Object IO.StreamReader($fs)
                $text = $partial + $sr.ReadToEnd()
                $s.Offset = $fs.Length
                $cut = $text.LastIndexOf("`n")
                if ($cut -ge 0) { $partial = $text.Substring($cut + 1); $text = $text.Substring(0, $cut) } else { $partial = $text; $text = '' }
                foreach ($line in $text -split "`r?`n") {
                    if ($line -match 'frame times: (\d+) frames, median ([\d.]+) ms') {
                        $ms = [double]::Parse($Matches[2], $inv)
                        if ($ms -ge 8.0) {
                            $f = 1000.0 / $ms; $fps.Add($f); $win.Add($f)
                            if ($f -lt 10) { $s.Stalls++; $lowRun++ } else { $lowRun = 0 }
                            if ($lowRun -eq 15) { Alert 'stall' (Get-VictoryMessage watch-stall) 180 }
                        }
                    }
                    elseif ($line -match 'host memory pressure.*available_commit_mib=(\d+)') { $s.Pressure++; Alert 'pressure' (Get-VictoryMessage watch-pressure @{left = $Matches[1]}) }
                    elseif ($line -match '0x8007000E') { $s.Oom++; Alert 'oom' (Get-VictoryMessage watch-oom @{count = $s.Oom}) 60 }
                    elseif ($line -match '^\S+\s+ERROR\s+(.*)$') { $s.Errors++; $m = $Matches[1]; Alert 'error' (Get-VictoryMessage watch-log-error @{error = $m.Substring(0, [math]::Min(180, $m.Length))}) 90 }
                    elseif ($line -match 'DLSS Frame Generation (switched|is on with)|more frames asked than this card') { $m = $line -replace '^\S+\s+\S+\s+', ''; Emit (Get-VictoryMessage watch-framegen @{message = $m.Substring(0, [math]::Min(160, $m.Length))}) }
                    elseif ($line -match 'title suspended; ending the title') { $s.Suspended = $true }
                }
                $sr.Dispose()
            }
            $fs.Dispose()
        } catch { }
    }

    # --- a hang: the game (not the preload) runs, but its log has not moved, or Windows finds its window not
    # responding. A start froze like this on 2026-11-28 (log stopped 3 s in; Windows closed it 4 min later).
    $games = @($procs | Where-Object { $cmdOf[$_.Id] -notmatch '\s(preload|warm)(\s|$)' })
    if ($games.Count -and -not $preloading) {
        if (-not $logMovedAt) { $logMovedAt = Get-Date }
        $quiet = ((Get-Date) - $logMovedAt).TotalSeconds
        # (A log set to warnings only, VICTORY_LOG=warn, is quiet anyway: no alert then.)
        if ($quiet -ge 60 -and "$env:VICTORY_LOG" -notmatch '^\s*(warn|error)') { Alert 'quiet' (Get-VictoryMessage watch-log-quiet @{seconds = ('{0:N0}' -f $quiet)}) 120 }
        $stuck = @($games | Where-Object { $_.MainWindowHandle -ne [IntPtr]::Zero -and -not $_.Responding })
        if ($stuck.Count) { $notResponding++ } else { $notResponding = 0 }
        if ($notResponding -eq 3) { Alert 'hung' (Get-VictoryMessage watch-not-responding) 120 }
    } else { $logMovedAt = $null; $notResponding = 0 }

    # --- the PC
    $os = Get-CimInstance Win32_OperatingSystem
    $commitMB = [int]($os.FreeVirtualMemory / 1KB)
    if ($s.GameSeen -and $commitMB -lt $s.MinCommitMB) { $s.MinCommitMB = $commitMB }
    if ($s.GameSeen -and $commitMB -lt 5120) { Alert 'commit' (Get-VictoryMessage watch-low-commit @{free = ('{0:N1}' -f ($commitMB / 1024))}) 90 }
    # The game's memory: not the preload or its pipeline workers.
    $gameMB = [int](($games | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB)
    if ($gameMB -gt $s.PeakGameMB) { $s.PeakGameMB = $gameMB }
    $cpuNow = ($procs | ForEach-Object { $_.TotalProcessorTime.TotalSeconds } | Measure-Object -Sum).Sum
    $at = Get-Date
    if ($null -ne $prevCpu -and $procs.Count -and $cpuNow -ge $prevCpu) { $cpuPct.Add(100 * ($cpuNow - $prevCpu) / (($at - $prevAt).TotalSeconds * $logical)) }
    $prevCpu = $cpuNow; $prevAt = $at
    $smi = nvidia-smi --query-gpu=utilization.gpu,memory.used,memory.total,temperature.gpu,power.draw --format=csv,noheader,nounits 2>$null | Select-Object -First 1
    $vramMB = 0; $vramTotal = 0; $temp = 0; $watts = 0
    # (Recent drivers give the temperature with decimals: "3, 1114, 16376, 41.32, 36.40".)
    if ($smi -match '^\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+),\s*([\d.]+)') {
        $gpuUtil.Add([double]::Parse($Matches[1], $inv)); $vramMB = [int][double]::Parse($Matches[2], $inv); $vramTotal = [int][double]::Parse($Matches[3], $inv)
        $temp = [int][math]::Round([double]::Parse($Matches[4], $inv)); $watts = [double]::Parse($Matches[5], $inv)
        if ($s.GameSeen -and $vramMB -gt $s.PeakVramMB) { $s.PeakVramMB = $vramMB }
        if ($temp -gt $s.MaxTempC) { $s.MaxTempC = $temp }
        if ($temp -ge 84) { Alert 'temp' (Get-VictoryMessage watch-temperature @{temp = $temp}) 300 }
    }

    # --- the periodic report
    if (((Get-Date) - $lastReport).TotalSeconds -ge $ReportEvery -and $procs.Count) {
        $cpuAvg = if ($cpuPct.Count) { ($cpuPct | Measure-Object -Average).Average } else { 0 }
        $gpuAvg = if ($gpuUtil.Count) { ($gpuUtil | Measure-Object -Average).Average } else { 0 }
        $sys = (Get-VictoryMessage watch-system @{commit = ('{0:N1}' -f ($commitMB / 1024)); ram = ('{0:N1}' -f ($gameMB / 1024)); cpu = ('{0:N0}' -f $cpuAvg); gpu = ('{0:N0}' -f $gpuAvg); used = ('{0:N1}' -f ($vramMB / 1024)); total = ('{0:N1}' -f ($vramTotal / 1024)); temp = $temp; watts = ('{0:N0}' -f $watts)})
        if ($preloading) {
            $c = CacheMB
            Emit (Get-VictoryMessage watch-preload-status @{minutes = ('{0:N0}' -f ((Get-Date) - $preloadAt).TotalMinutes); cache = $c; growth = ($c - $preloadCache); system = $sys})
        } elseif ($win.Count) {
            $fg = if ($s.FgOn -and $s.FgOn -ne '0') { " " + (Get-VictoryMessage watch-framegen-status @{factor = $s.FgOn; shown = ('{0:N0}' -f ((Pct $win 0.5) * [int]$s.FgOn))}) } else { '' }
            Emit (Get-VictoryMessage watch-game-status @{median = ('{0:N1}' -f (Pct $win 0.5)); low = ('{0:N1}' -f (Pct $win 0.05)); framegen = $fg; stalls = @($win | Where-Object { $_ -lt 10 }).Count; system = $sys})
        } else {
            Emit (Get-VictoryMessage watch-menu-status @{system = $sys})
        }
        $win.Clear(); $gpuUtil.Clear(); $cpuPct.Clear(); $lastReport = Get-Date
    }
    Save
    Start-Sleep -Seconds 5
}
Save
