# Runs a victory-probe-mod test plan in the running game and writes a report.
#
#   powershell -File tools\victory-probe-mod\run-plan.ps1 -Plan tools\victory-probe-mod\plans\bench-example.txt
#
# The game must be running with the mod (docs/victory-probe-mod.md), started
# with `--set VICTORY_KEYS_FILE=<file>` so the plan can move the player a
# little before each teleport (else the game window needs the focus). This
# script sends `plan <file>` to the mod, prints its progress, and when the
# plan ends, puts each measured stretch (`wait`) together with the frame
# times the layer logs every few seconds:
#
#   - medians over the stretch, less its first -SkipSeconds, of: fps, ms a
#     frame, the 95th percentile frame time, ms preparing on the submitting
#     thread (CPU), ms of card time (the card meter's sum over its kinds of
#     list), draws a frame and dropped draws;
#   - where the camera looked at the end (yaw/pitch in degrees);
#   - the stretch's screenshot.
#
# The report (report.md, report.csv) goes into the run's folder, beside its
# screenshots: %LOCALAPPDATA%\victory\probe\runs\<time>-<plan>\. Nothing is
# written inside the repository.
param(
    [Parameter(Mandatory)][string]$Plan,
    # Seconds at the start of each stretch left out (the scene streams in).
    [int]$SkipSeconds = 10,
    [int]$TimeoutMinutes = 60
)
$ErrorActionPreference = 'Stop'
$probe = Join-Path $env:LOCALAPPDATA 'victory\probe'
$plan = (Resolve-Path $Plan).Path
$state = Join-Path $probe 'state.txt'
$modLog = Join-Path $probe 'mod-log.txt'

# The mod is running: its state file is fresh.
if (-not (Test-Path $state) -or ((Get-Date) - (Get-Item $state).LastWriteTime).TotalSeconds -gt 5) {
    throw "victory-probe-mod is not running (no fresh $state): start the game with the mod first"
}
$gameLog = Get-ChildItem (Join-Path $env:LOCALAPPDATA 'victory\logs\*.log') | Sort-Object LastWriteTime | Select-Object -Last 1
if (-not $gameLog) { throw 'no VIctory log in %LOCALAPPDATA%\victory\logs' }

$start = @(Get-Content $modLog -Encoding UTF8).Count
Add-Content (Join-Path $probe 'mod.txt') "plan $plan"
Write-Host "plan $plan sent; following $modLog"

# Follow the mod's log until the plan ends.
$seen = $start
$until = (Get-Date).AddMinutes($TimeoutMinutes)
$end = $null
while (-not $end) {
    if ((Get-Date) -gt $until) { throw "the plan did not end in $TimeoutMinutes minutes" }
    Start-Sleep -Milliseconds 500
    $lines = @(Get-Content $modLog -Encoding UTF8)
    if ($lines.Count -le $seen) { continue }
    foreach ($l in $lines[$seen..($lines.Count - 1)]) {
        Write-Host "  $l"
        if ($l -match '^Test plan not run: ') { $end = $l }
        if ($l -match '^plan: (done|failed|stopped)') { $end = $l }
    }
    $seen = $lines.Count
}
$all = @(Get-Content $modLog -Encoding UTF8)[$start..($seen - 1)]
if ($end -match '^Test plan not run') { throw $end }

# The stretches, and the layer's frame lines.
$segments = foreach ($l in $all) {
    if ($l -match '^plan: segment (\d+) "(.*)" from (\S+) to (\S+)(?: view (\S+))? shot (.*)$') {
        [pscustomobject]@{ N = [int]$Matches[1]; Label = $Matches[2]
            From = [datetime]::Parse($Matches[3]).ToUniversalTime(); To = [datetime]::Parse($Matches[4]).ToUniversalTime(); View = $Matches[5]; Shot = $Matches[6] }
    }
}
# The layer's lines: every few seconds the frame line, and about every
# second the frame times and the card meter.
$frameLine = '^(\S+)\s+INFO victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing.*?\), (\d+) draws/frame, dropped (\d+)'
$timesLine = '^(\S+)\s+INFO victory_gpu::frame_times: frame times: .*?p95 ([\d.]+)'
$cardLine = '^(\S+)\s+INFO victory_gpu::cardmeter: the card''s time per frame by kind of list[^:]*\): (.*)$'
$frames = New-Object System.Collections.Generic.List[object]
$p95s = New-Object System.Collections.Generic.List[object]
$cards = New-Object System.Collections.Generic.List[object]
foreach ($l in (Get-Content $gameLog.FullName -Encoding UTF8)) {
    if ($l -match $frameLine) {
        $frames.Add([pscustomobject]@{ At = [datetime]::Parse($Matches[1]).ToUniversalTime(); Fps = [double]$Matches[2]; Ms = [double]$Matches[3]
            Cpu = [double]$Matches[4]; Draws = [int]$Matches[5]; Dropped = [int]$Matches[6] })
    } elseif ($l -match $timesLine) {
        $p95s.Add([pscustomobject]@{ At = [datetime]::Parse($Matches[1]).ToUniversalTime(); P95 = [double]$Matches[2] })
    } elseif ($l -match $cardLine) {
        $at = [datetime]::Parse($Matches[1]).ToUniversalTime()
        $sum = 0.0; foreach ($m in [regex]::Matches($Matches[2], '([\d.]+) ms in')) { $sum += [double]$m.Groups[1].Value }
        $cards.Add([pscustomobject]@{ At = $at; Gpu = $sum })
    }
}
function Median($xs) {
    $s = @($xs | Sort-Object)
    if (-not $s.Count) { return $null }
    if ($s.Count % 2) { return $s[[int][math]::Floor($s.Count / 2)] }
    ($s[$s.Count / 2 - 1] + $s[$s.Count / 2]) / 2
}
# A function's output is unrolled: one match comes back as the object itself, and a [pscustomobject]
# has no Count in Windows PowerShell 5.1. So each call is wrapped in @() where it is used (found by
# Yuanzer in a stretch with a single frame line, #2825).
function Within($xs, $g) { $xs | Where-Object { $_.At -ge $g.From.AddSeconds($SkipSeconds) -and $_.At -le $g.To } }
$rows = foreach ($g in $segments) {
    $in = @(Within $frames $g)
    [pscustomobject]@{
        Stretch = $g.N; Label = $g.Label; Samples = $in.Count
        Fps = Median ($in | ForEach-Object Fps); MsFrame = Median ($in | ForEach-Object Ms)
        P95Ms = Median (@(Within $p95s $g) | ForEach-Object P95)
        CpuMs = Median ($in | ForEach-Object Cpu); GpuMs = Median (@(Within $cards $g) | ForEach-Object Gpu)
        Draws = Median ($in | ForEach-Object Draws); Dropped = Median ($in | ForEach-Object Dropped)
        View = $g.View; Shot = $g.Shot
    }
}

# The report, in the run's folder.
$dir = ($all | Where-Object { $_ -match '^plan: folder (.*)$' } | ForEach-Object { $Matches[1] } | Select-Object -Last 1)
if (-not $dir) { $dir = Join-Path $probe ('runs\{0}-{1}' -f (Get-Date -Format 'yyyyMMdd-HHmmss'), [IO.Path]::GetFileNameWithoutExtension($plan)) }
$null = New-Item -ItemType Directory -Force $dir
$name = 'report'
$rows | Export-Csv (Join-Path $dir "$name.csv") -NoTypeInformation -Encoding UTF8
$md = @("# Test plan $([IO.Path]::GetFileName($plan))", '',
    "Game log: $($gameLog.Name). Medians of the layer's frame lines in each stretch, less its first $SkipSeconds s.", '',
    "Result: $end", '',
    'CPU ms: preparing on the submitting thread. GPU ms: the card meter (time the card spends in lists, per frame).', '',
    '| # | stretch | samples | fps | ms/frame | p95 ms | CPU ms | GPU ms | draws | dropped | camera | screenshot |',
    '|---|---|---|---|---|---|---|---|---|---|---|---|')
foreach ($r in $rows) {
    $md += '| {0} | {1} | {2} | {3} | {4} | {5} | {6} | {7} | {8} | {9} | {10} | {11} |' -f $r.Stretch, $r.Label, $r.Samples, $r.Fps, $r.MsFrame, $r.P95Ms, $r.CpuMs, $r.GpuMs, $r.Draws, $r.Dropped, $r.View, (Split-Path $r.Shot -Leaf)
}
$actions = @(Get-ChildItem $dir -Filter '*-p*-*.bmp' -ErrorAction SilentlyContinue | Where-Object { $_.Name -match '^\d+-(pre|post)-' } | Sort-Object Name)
if ($actions.Count) {
    $md += '', '## Before and after each action', ''
    foreach ($a in $actions) { $md += "- $($a.Name)" }
}
Set-Content (Join-Path $dir "$name.md") $md -Encoding UTF8
$rows | Format-Table Stretch, Label, Samples, Fps, MsFrame, P95Ms, CpuMs, GpuMs, Draws, Dropped, View -AutoSize | Out-String | Write-Host
Write-Host "report: $(Join-Path $dir "$name.md")"
if ($end -notmatch '^plan: done') { exit 1 }
