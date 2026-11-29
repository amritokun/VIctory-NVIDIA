# Summarises one VIctory log for the R9 M0-R measurement (docs/r9-opus/08-PRIMEIRO-ATAQUE.md).
# Reads the log only and writes nothing. Window times are the local clock (the log is stamped in UTC).
#
#   .\scripts\m0r-summary.ps1 -Log <file> -From 21:10:00 -To 21:12:00
#   .\scripts\m0r-summary.ps1 -Log <file> -From 21:13:00 -To 21:16:00 -FootMedian 55.2   (driving window)
#
# -FootMedian is the on-foot "frame median" of the same run; with it the driving window also reports the
# slow mode: the seconds whose median frame is at least 1.5 times it (duration) and the median of those
# seconds divided by it (intensity).
param(
    [Parameter(Mandatory)][string]$Log,
    [string]$From,
    [string]$To,
    [double]$FootMedian = 0
)
$ErrorActionPreference = 'Stop'
$inv = [Globalization.CultureInfo]::InvariantCulture
$utc = [Globalization.DateTimeStyles]::AssumeUniversal -bor [Globalization.DateTimeStyles]::AdjustToUniversal

function Get-Stamp([string]$line) {
    if ($line -match '^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(\.\d+)?Z)') {
        return [DateTime]::Parse($Matches[1], $inv, $utc)
    }
    return $null
}
function Get-Median([double[]]$xs) {
    if (-not $xs -or $xs.Count -eq 0) { return [double]::NaN }
    $s = @($xs | Sort-Object)
    return [double]$s[[int][math]::Floor(($s.Count - 1) / 2)]
}
function Get-Pct([double[]]$xs, [double]$q) {
    if (-not $xs -or $xs.Count -eq 0) { return [double]::NaN }
    $s = @($xs | Sort-Object)
    return [double]$s[[int][math]::Round(($s.Count - 1) * $q)]
}
function ConvertTo-Num([string]$v) { return [double]::Parse($v, $inv) }

$lines = [IO.File]::ReadAllLines((Resolve-Path -LiteralPath $Log).ProviderPath)
$first = $null
foreach ($l in $lines) { $s = Get-Stamp $l; if ($s) { $first = $s; break } }
if (-not $first) { throw "no timestamped line in $Log" }
function To-Utc([string]$hms) { return ($first.ToLocalTime().Date + [TimeSpan]::Parse($hms)).ToUniversalTime() }
$fromUtc = if ($From) { To-Utc $From } else { [DateTime]::MinValue }
$toUtc = if ($To) { To-Utc $To } else { [DateTime]::MaxValue }

$secMedian = New-Object System.Collections.Generic.List[double]
$secP95 = New-Object System.Collections.Generic.List[double]
$frameMs = New-Object System.Collections.Generic.List[double]
$draws = New-Object System.Collections.Generic.List[double]
$busy = New-Object System.Collections.Generic.List[double]
$stood = New-Object System.Collections.Generic.List[double]
$prep = New-Object System.Collections.Generic.List[double]
$refresh = New-Object System.Collections.Generic.List[double]
$ownUsed = New-Object System.Collections.Generic.List[double]
$ownBudget = New-Object System.Collections.Generic.List[double]
$sharedUsed = New-Object System.Collections.Generic.List[double]
$frames = 0; $over50 = 0; $over100 = 0
$limits = @()

foreach ($l in $lines) {
    if ($l -match 'card buffer limits|card room for windows') { $limits += ($l -replace '^\S+\s+INFO\s+', '') }
    $s = Get-Stamp $l
    if (-not $s -or $s -lt $fromUtc -or $s -gt $toUtc) { continue }
    if ($l -match 'frame times: (\d+) frames, median ([\d.]+) ms, p95 ([\d.]+), p99 [\d.]+, longest [\d.]+; (\d+) over 50 ms, (\d+) over 100 ms') {
        $frames += [int]$Matches[1]; $secMedian.Add((ConvertTo-Num $Matches[2])); $secP95.Add((ConvertTo-Num $Matches[3]))
        $over50 += [int]$Matches[4]; $over100 += [int]$Matches[5]
    } elseif ($l -match '([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing.*?\), (\d+) draws/frame') {
        $frameMs.Add((ConvertTo-Num $Matches[2])); $draws.Add((ConvertTo-Num $Matches[4]))
    } elseif ($l -match "the card's clock per frame: nothing of ours queued ([\d.]+) ms \(the card about (\d+)% busy.*?stood waiting for the card ([\d.]+) ms") {
        $busy.Add((ConvertTo-Num $Matches[2])); $stood.Add((ConvertTo-Num $Matches[3]))
    } elseif ($l -match 'preparing per frame, the submitting thread: ([\d.]+) ms in its submissions.*?\(refreshes ([\d.]+) in') {
        $prep.Add((ConvertTo-Num $Matches[1])); $refresh.Add((ConvertTo-Num $Matches[2]))
    } elseif ($l -match "the card's own: budget (\d+) MB, in use (\d+) MB.*?the PC's shared with the card: budget \d+ MB, in use (\d+) MB") {
        $ownBudget.Add((ConvertTo-Num $Matches[1])); $ownUsed.Add((ConvertTo-Num $Matches[2])); $sharedUsed.Add((ConvertTo-Num $Matches[3]))
    }
}

# G: the card busy share of each 5-second line times that line's frame time (paired in order).
$g = New-Object System.Collections.Generic.List[double]
for ($i = 0; $i -lt [math]::Min($busy.Count, $frameMs.Count); $i++) { $g.Add($frameMs[$i] * $busy[$i] / 100.0) }

$header = $lines | Where-Object { $_ -like '# console=*' } | Select-Object -First 1
$sw = if ($header -match 'switches: (.*)$') { ($Matches[1] -split ' ' | Where-Object { $_ -match '^VICTORY_(LEVELS_ON_DEMAND|RESIDENCY_HIGH|CARD_BUFFERS_MB|CARD_WINDOWS_MB|UPLOAD_AHEAD|FRAMEGEN|FRAMEGEN_X|DLSS_MODE|MEMORY_TRACE)=' }) -join ' ' } else { '(no header)' }
$console = if ($header -match 'console=(\S+)') { $Matches[1] } else { '?' }

"log            : $Log"
"window (local) : $From .. $To   ($($secMedian.Count) one-second lines, $frames frames)"
"profile        : console=$console  $sw"
"frame median   : {0:N1} ms   (median of per-second medians)" -f (Get-Median $secMedian.ToArray())
"frame p95      : {0:N1} ms   (median of per-second p95; approximate)" -f (Get-Median $secP95.ToArray())
"frames >50/>100: $over50 / $over100"
"fps line       : {0:N1} ms/frame, {1:N0} draws/frame" -f (Get-Median $frameMs.ToArray()), (Get-Median $draws.ToArray())
"G (card busy)  : {0:N1} ms/frame  ({1:N0}% busy)   CPU stood waiting for the card {2:N1} ms" -f (Get-Median $g.ToArray()), (Get-Median $busy.ToArray()), (Get-Median $stood.ToArray())
"C (submitting) : {0:N1} ms/frame  (refreshes {1:N1})" -f (Get-Median $prep.ToArray()), (Get-Median $refresh.ToArray())
"VRAM own       : {0:N0} of {1:N0} MB budget; shared in use {2:N0} MB  (needs VICTORY_MEMORY_TRACE=1)" -f (Get-Median $ownUsed.ToArray()), (Get-Median $ownBudget.ToArray()), (Get-Median $sharedUsed.ToArray())
if ($FootMedian -gt 0 -and $secMedian.Count -gt 0) {
    $slow = @($secMedian | Where-Object { $_ -ge 1.5 * $FootMedian })
    $intensity = if ($slow.Count -gt 0) { (Get-Median $slow) / $FootMedian } else { 0 }
    "slow mode      : {0} s of {1} s at >= 1.5x the on-foot median; intensity {2:N2}x" -f $slow.Count, $secMedian.Count, $intensity
}
if ($limits.Count -gt 0) { "limits         : " + (($limits | Select-Object -First 2) -join " | ") }
