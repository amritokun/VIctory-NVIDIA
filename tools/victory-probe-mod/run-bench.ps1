# Runs a victory-probe-mod test plan on several variants of the game, one after another, with nobody at
# the PC, and puts the reports side by side. For each variant and repeat it starts the game with a keys
# file, presses Enter until the world is loaded (Continue), runs the plan with run-plan.ps1, makes sure
# the game is closed cleanly (WM_SYSCOMMAND/SC_CLOSE, as the window's close button does), and keeps the
# plan's report. Then it writes summary.md and summary.csv: per measured stretch, each variant's median
# fps, ms a frame, p95, CPU and GPU ms over its repeats.
#
#   .\run-bench.ps1 -Game D:\game -Plan plans\bench-example.txt
#   .\run-bench.ps1 -Game D:\game -Plan plans\bench-example.txt -Variants 'base','fix@victory-fix.exe' -Repeats 2
#   .\run-bench.ps1 -Game D:\game -Plan my-plan.txt -Variants 'on','off=VICTORY_RESIDENCY_PRIORITY=0'
#
# A variant is 'name[@exe][=VAR=VALUE;VAR2=VALUE2]': an exe in the game folder (or a full path) in place
# of -Exe, and switches given as --set. 'default' has neither. Repeats go round the variants (A B A B), so
# a drift over time does not land on one of them. Everything goes to
# %LOCALAPPDATA%\victory\probe\runs\bench-<time>-<plan>\ (each plan run keeps its own folder too).
# Needs victory-probe-mod installed in %LOCALAPPDATA%\victory\mods (docs/victory-probe-mod.md).
param(
    [Parameter(Mandatory)][string]$Plan,
    [string]$Game = '',
    [string[]]$Variants = @('default'),
    [ValidateRange(1, 20)][int]$Repeats = 1,
    [string]$Exe = '',
    # The usual options for `victory play`, and switches every variant gets.
    [string[]]$Options = @('--res', '1080to1440', '--dlss', 'balanced', '--no-framegen-ready'),
    [string[]]$Set = @(),
    [ValidateRange(60, 900)][int]$MaxLoadSec = 300,
    [int]$SkipSeconds = 10
)
$ErrorActionPreference = 'Stop'
$here = $PSScriptRoot
$plan = (Resolve-Path $Plan).Path
if (-not $Game) {
    if (Test-Path (Join-Path (Get-Location) 'victory.exe')) { $Game = (Get-Location).Path } else { throw 'give -Game <the folder with victory.exe and the title>' }
}
$title = Join-Path $Game 'game_scarlett_master.exe'
if (-not $Exe) { $Exe = Join-Path $Game 'victory.exe' }
foreach ($f in $Exe, $title) { if (-not (Test-Path $f)) { throw "no $f" } }
$Variants = @($Variants | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$probe = Join-Path $env:LOCALAPPDATA 'victory\probe'
$state = Join-Path $probe 'state.txt'
$modLog = Join-Path $probe 'mod-log.txt'
$out = Join-Path $probe ('runs\bench-{0}-{1}' -f (Get-Date -Format 'yyyyMMdd-HHmmss'), [IO.Path]::GetFileNameWithoutExtension($plan))
$null = New-Item -ItemType Directory -Force $out

Add-Type -Namespace RunBench -Name Win -MemberDefinition @'
[DllImport("user32.dll")] public static extern bool PostMessage(System.IntPtr hWnd, uint msg, System.IntPtr w, System.IntPtr l);
'@
function Get-Game { @(Get-Process -ErrorAction SilentlyContinue | Where-Object { $_.ProcessName -like 'victory*' }) }
function Close-Game([int]$waitSec = 90) {
    foreach ($p in Get-Game) {
        $p.Refresh()
        if ($p.MainWindowHandle -ne [IntPtr]::Zero) { [void][RunBench.Win]::PostMessage($p.MainWindowHandle, 0x0112, [IntPtr]0xF060, [IntPtr]::Zero) }
    }
    $until = (Get-Date).AddSeconds($waitSec)
    while ((Get-Game).Count -and (Get-Date) -lt $until) { Start-Sleep 1 }
    # The game is never killed (it may be saving); a game that does not close stops the batch instead.
    -not (Get-Game).Count
}
function Start-Game([string]$keys, [string[]]$sets, [string]$exe) {
    $argv = @('play', $title) + $Options
    foreach ($s in @("VICTORY_KEYS_FILE=$keys") + $Set + @($sets | Where-Object { $_ })) { $argv += '--set', $s }
    Start-Process -FilePath $exe -ArgumentList $argv -WorkingDirectory $Game -PassThru
}
# In the world: the mod's state file, written since the start, finds the player (or them in a vehicle).
function Test-World([datetime]$since) {
    if (-not (Test-Path $state) -or (Get-Item $state).LastWriteTime -lt $since) { return $false }
    $s = Get-Content $state -ErrorAction SilentlyContinue
    $s -match 'vehicle=1' -or ($s -match 'phase=(\S+)' -and $Matches[1] -notin 'no-player', 'no-offsets')
}
function Median($xs) {
    $s = @($xs | Where-Object { $null -ne $_ -and $_ -ne '' } | ForEach-Object { [double]$_ } | Sort-Object)
    if (-not $s.Count) { return $null }
    if ($s.Count % 2) { return $s[[int][math]::Floor($s.Count / 2)] }
    ($s[$s.Count / 2 - 1] + $s[$s.Count / 2]) / 2
}

if ((Get-Game).Count) { throw 'the game is running already: close it first' }
$runs = New-Object System.Collections.Generic.List[object]
$halt = $false
:batch foreach ($rep in 1..$Repeats) {
    foreach ($spec in $Variants) {
        $head, $setText = $spec -split '=', 2
        $name, $exeName = $head -split '@', 2
        $runExe = if ($exeName) { if (Split-Path $exeName -IsAbsolute) { $exeName } else { Join-Path $Game $exeName } } else { $Exe }
        if (-not (Test-Path $runExe)) { Write-Host "no ${runExe}: $name skipped" -ForegroundColor Red; continue }
        $sets = @(if ($setText) { $setText -split ';' | Where-Object { $_ } })
        $keys = Join-Path $out "keys-$name-$rep.txt"; Set-Content -Path $keys -Value '' -NoNewline
        Write-Host "`n=== $name (run $rep of $Repeats) $(Get-Date -Format HH:mm:ss) $(Split-Path -Leaf $runExe) $($sets -join ' ')" -ForegroundColor Cyan
        $since = Get-Date
        $null = Start-Game $keys $sets $runExe
        $world = $false; $relaunched = $false; $note = ''
        $until = (Get-Date).AddSeconds($MaxLoadSec)
        Start-Sleep 6
        $tick = 0
        while ((Get-Date) -lt $until) {
            if (Test-World $since) { $world = $true; break }
            # The world is looked for every second, Enter pressed every third.
            if ($tick++ % 3) { Start-Sleep 1; continue }
            if (-not (Get-Game).Count) {
                # The first start of a new build ends and starts itself again after its shader warm-up,
                # without our switches: let it, close that one, and start again (warmed up now).
                Start-Sleep 8
                if ((Get-Game).Count -and -not $relaunched) {
                    Write-Host 'warm-up restart seen: starting again with the switches' -ForegroundColor Yellow
                    Start-Sleep 15
                    if (-not (Close-Game 90)) { $note = 'the warmed-up game did not close: batch stopped, close it by hand'; $halt = $true; break }
                    $since = Get-Date; Set-Content -Path $keys -Value '' -NoNewline
                    $null = Start-Game $keys $sets $runExe; $relaunched = $true; Start-Sleep 12; continue
                }
                if (-not (Get-Game).Count) { $note = 'the game ended while loading'; break }
            }
            Add-Content -Path $keys -Value 'Enter 0.2' -Encoding ascii
            Start-Sleep 1
        }
        # After a load the game takes no teleport until the player has moved once, and it ignores keys
        # while the loading picture still shows (the player is found behind it). On foot, a step is
        # asked for every 2.5 s until the mod says `ready` (20 s at most), so the plan's first goto does
        # not spend its tries on it (one walk sent once was lost behind the picture in 7 of 8 runs).
        if ($world) {
            $settle = (Get-Date).AddSeconds(20)
            while ((Get-Date) -lt $settle) {
                $s = Get-Content $state -ErrorAction SilentlyContinue
                if ($s -match 'phase=ready|vehicle=1') { break }
                if ($s -match 'phase=need-move') { Add-Content -Path $keys -Value 'W 1' -Encoding ascii }
                Start-Sleep -Milliseconds 2500
            }
        }
        $report = $null; $result = ''
        if (-not $world) {
            if (-not $note) { $note = if ((Select-String -Path $modLog -Pattern '^victory-probe-mod: image' -Quiet) -and (Get-Item $modLog).LastWriteTime -ge $since) { 'the world was not reached' } else { 'victory-probe-mod did not start (not installed, or this build does not load mods)' } }
            Write-Host $note -ForegroundColor Red
        } else {
            Write-Host "in the world $(Get-Date -Format HH:mm:ss); running the plan" -ForegroundColor Green
            $lines = & powershell -NoProfile -File (Join-Path $here 'run-plan.ps1') -Plan $plan -SkipSeconds $SkipSeconds 2>&1
            $lines | Where-Object { $_ -match '^\s+(plan: (done|failed|stopped)|Test plan not run)' } | ForEach-Object { Write-Host $_ }
            $report = ($lines | Where-Object { $_ -match '^report: (.*)$' } | ForEach-Object { $Matches[1] } | Select-Object -Last 1)
            $result = ($lines | Where-Object { $_ -match 'plan: (done|failed|stopped)' } | Select-Object -Last 1)
        }
        # A plan that ends with `end` closes the game itself; wait for that, else close it.
        $until = (Get-Date).AddSeconds(60)
        while ((Get-Game).Count -and (Get-Date) -lt $until) { Start-Sleep -Milliseconds 500 }
        if (-not $halt -and (Get-Game).Count -and -not (Close-Game 90)) { $note = ($note + ' the game did not close in 90 s: batch stopped, close it by hand').Trim(); $halt = $true }
        $runs.Add([pscustomobject]@{ Variant = $name; Run = $rep; Exe = Split-Path -Leaf $runExe; Sets = ($sets -join ' '); Report = $report; Result = "$result".Trim(); Note = $note })
        if ($halt) { Write-Host $note -ForegroundColor Red; break batch }
        Start-Sleep 1
    }
}

# Side by side: per stretch, each variant's medians over its runs.
$rows = foreach ($r in $runs | Where-Object { $_.Report }) {
    $csv = [IO.Path]::ChangeExtension($r.Report, 'csv')
    if (Test-Path $csv) { Import-Csv $csv | ForEach-Object { $_ | Add-Member Variant $r.Variant -PassThru | Add-Member Run $r.Run -PassThru } }
}
$names = @($Variants | ForEach-Object { (($_ -split '=', 2)[0] -split '@', 2)[0] })
$stretches = @($rows | ForEach-Object Label | Select-Object -Unique)
$summary = foreach ($label in $stretches) {
    $o = [ordered]@{ Stretch = $label }
    foreach ($n in $names) {
        $in = @($rows | Where-Object { $_.Label -eq $label -and $_.Variant -eq $n })
        $o["$n fps"] = Median ($in | ForEach-Object Fps)
        $o["$n ms"] = Median ($in | ForEach-Object MsFrame)
        $o["$n p95"] = Median ($in | ForEach-Object P95Ms)
        $o["$n CPU"] = Median ($in | ForEach-Object CpuMs)
        $o["$n GPU"] = Median ($in | ForEach-Object GpuMs)
        $o["$n draws"] = Median ($in | ForEach-Object Draws)
    }
    [pscustomobject]$o
}
$summary | Export-Csv (Join-Path $out 'summary.csv') -NoTypeInformation -Encoding UTF8
$md = @("# Bench: $([IO.Path]::GetFileName($plan))", '', "Variants: $($Variants -join ', '); repeats: $Repeats. Medians over each variant's runs.", '')
$cols = @('Stretch') + @(foreach ($n in $names) { "$n fps", "$n ms", "$n p95", "$n GPU" })
$md += '| ' + ($cols -join ' | ') + ' |'
$md += '|' + ('---|' * $cols.Count)
foreach ($s in $summary) { $md += '| ' + (($cols | ForEach-Object { $s.$_ }) -join ' | ') + ' |' }
$md += '', '## Runs', '', '| variant | run | exe | switches | result | note | report |', '|---|---|---|---|---|---|---|'
foreach ($r in $runs) { $md += "| $($r.Variant) | $($r.Run) | $($r.Exe) | $($r.Sets) | $($r.Result) | $($r.Note) | $($r.Report) |" }
$md += '', 'Draws differing much between variants at the same stretch mean a different view (people, traffic, the camera against a wall): read that stretch with care.'
Set-Content (Join-Path $out 'summary.md') $md -Encoding UTF8
$summary | Format-Table -AutoSize | Out-String -Width 300 | Write-Host
Write-Host "summary: $(Join-Path $out 'summary.md')"
if (@($runs | Where-Object { $_.Result -notmatch 'plan: done' }).Count) { exit 1 }
