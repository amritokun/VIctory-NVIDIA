# Frame diagnostics: a diagnostics build of the game started in a run folder of its own, with a series of
# timelines (VICTORY_TIMELINE) and, asked for, the detail switches that go with them (docs/diagnostics.md).
#
#   .\START_FRAME_DIAG.ps1 -Check -SaveData D:\victory-data\data         is everything there? starts nothing
#   .\START_FRAME_DIAG.ps1 -GameExe D:\MyDump\game.exe -SaveData D:\victory-data\data
#   .\START_FRAME_DIAG.ps1 -GameExe ... -SaveData ... -WakeDetail -HostFenceDetail -FileTrace
#   .\START_FRAME_DIAG.ps1 -GameExe ... -SaveData ... -SampleTargets     thread ids typed into a file while it runs
#   .\START_FRAME_DIAG.ps1 -SaveData ... -PrepareOnly                    the run folder alone
#
# Each start makes a new folder under -RunsDir (default %LOCALAPPDATA%\victory\frame-diag-runs) with a copy of
# the save data (checked file by file, so the run never writes the real saves), the DLSS5 feeder's runtime
# (render path feeder), an empty shader cache, the log, the timelines (timeline.001.json and its .txt, ...)
# and what the detail switches write. Nothing is written into this repository. Build first:
#   cargo build --locked --profile diag -p victory --features diagnostics
param(
    [string]$GameExe,
    # The save data to copy (VICTORY_DATA_DIR of normal play), e.g. D:\victory-data\data. Read only.
    [string]$SaveData = $env:VICTORY_DATA_DIR,
    # Where the run folders go; must not be inside this repository.
    [string]$RunsDir = (Join-Path $env:LOCALAPPDATA 'victory\frame-diag-runs'),
    # feeder: the DLSS5 feeder's ReShade host (-FeederDir, else VICTORY_FEEDER_DIR, else experiment-feeder\runtime
    # here), copied into the run; standard: the usual start.
    [ValidateSet('feeder', 'standard')][string]$RenderPath = 'feeder',
    [string]$FeederDir = '',
    # Another shader cache than the run's own empty one (faster starts, but then not a clean run).
    [string]$CacheDir = '',
    # The first timeline after this many seconds, then one every -IntervalSeconds (not back to back).
    [ValidateRange(0, 36000)][double]$AfterSeconds = 60,
    [ValidateRange(1, 600)][int]$Frames = 600,
    [ValidateRange(1, 16)][int]$CaptureCount = 12,
    [ValidateRange(5, 3600)][double]$IntervalSeconds = 10,
    [switch]$NoFrameGen,
    # VICTORY_WAKE_DIAG: long single-handle waits and the signals of handles waited on, with result and stack.
    [switch]$WakeDetail,
    # VICTORY_SAMPLE_ALL: every thread sampled, not only the title's submitting ones.
    [switch]$SampleAll,
    # VICTORY_SAMPLE_TIDS_FILE: the threads named in target-thread-ids.txt in the run folder (decimal, comma or
    # space separated, read again every 250 ms) sampled; -MonitorRegisters adds their registers.
    [switch]$SampleTargets,
    [switch]$MonitorRegisters,
    # VICTORY_FENCE_DIAG and VICTORY_HOST_FENCE_DIAG: console fence sets and host fence signals and waits.
    [switch]$FenceDetail,
    [switch]$HostFenceDetail,
    # VICTORY_FILE_TRACE: which files are opened and which parts read (paths, offsets, sizes; no contents).
    [switch]$FileTrace,
    [switch]$Check,
    [switch]$PrepareOnly
)
$ErrorActionPreference = 'Stop'
if ($SampleAll -and $SampleTargets) { throw 'Either -SampleAll or -SampleTargets, not both.' }
if ($MonitorRegisters -and -not $SampleTargets) { throw '-MonitorRegisters needs -SampleTargets.' }
# A relative path counts from the folder this was started in. [IO.Path]::GetFullPath alone counts from the
# process's folder, which a cd in this window does not change: the save data was looked for in one folder and
# copied from another, and the run folder went where the check for the repository had not looked.
function Get-Full([string]$Path) { if ($Path) { [IO.Path]::GetFullPath([IO.Path]::Combine($PWD.ProviderPath, $Path)) } else { $Path } }
$GameExe = Get-Full $GameExe; $SaveData = Get-Full $SaveData; $RunsDir = Get-Full $RunsDir; $CacheDir = Get-Full $CacheDir
$repo = $PSScriptRoot
$exe = Join-Path $repo 'target\diag\victory.exe'
$play = Join-Path $repo 'scripts\play-foxhound.ps1'
$runtime = if ($FeederDir) { $FeederDir } elseif ($env:VICTORY_FEEDER_DIR) { $env:VICTORY_FEEDER_DIR } else { Join-Path $repo 'experiment-feeder\runtime' }
# (No backslash at its end: robocopy reads one before a closing quote as part of the name.)
$runtime = (Get-Full $runtime).TrimEnd('\')
$ready = $true
if (-not (Test-Path -LiteralPath $exe -PathType Leaf)) { $ready = $false; Write-Host "Missing: $exe (the diagnostics build)" }
if (-not $SaveData -or -not (Test-Path -LiteralPath $SaveData -PathType Container)) { $ready = $false; Write-Host "Missing: the save data (-SaveData or VICTORY_DATA_DIR): '$SaveData'" }
if ($RenderPath -eq 'feeder') {
    foreach ($f in 'dxgi.dll', 'dlss5-feed.addon64', 'renodx-dlss5.addon64', 'ReShade.ini') {
        if (-not (Test-Path -LiteralPath (Join-Path $runtime $f) -PathType Leaf)) { $ready = $false; Write-Host "Missing: $f in $runtime" }
    }
}
$runsFull = [IO.Path]::GetFullPath($RunsDir).TrimEnd('\') + '\'
if ($runsFull.StartsWith(([IO.Path]::GetFullPath($repo).TrimEnd('\') + '\'), [StringComparison]::OrdinalIgnoreCase)) {
    $ready = $false; Write-Host "-RunsDir is inside the repository: $RunsDir"
}
Write-Host "Diagnostics build, save data and runtime ready: $ready"
$times = @(); for ($i = 0; $i -lt $CaptureCount; $i++) { $times += ($AfterSeconds + $i * $IntervalSeconds).ToString([Globalization.CultureInfo]::InvariantCulture) }
$schedule = $times -join '+'
Write-Host "Timelines: $CaptureCount x $Frames frames, from $AfterSeconds s on, every $IntervalSeconds s."
if ($Check) { if ($ready) { exit 0 } else { exit 1 } }
if (-not $ready) { throw 'Diagnostics build, save data, runtime or run folder not ready (see above).' }
if (-not $PrepareOnly -and (-not $GameExe -or -not (Test-Path -LiteralPath $GameExe -PathType Leaf))) { throw '-GameExe: the full path of the game executable.' }
# The save data is copied only while no game runs (exact names: victory_gpu-<hash>.exe and the like are not it).
if (Get-Process -Name 'victory', 'victory-menu' -ErrorAction SilentlyContinue) { throw 'VIctory is running: close the game first (nothing was ended here).' }
New-Item -ItemType Directory -Path $RunsDir -Force | Out-Null
$run = Join-Path ([IO.Path]::GetFullPath($RunsDir)) ([guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $run | Out-Null
function Copy-Tree([string]$From, [string]$To) {
    & robocopy $From $To /E /XJ /R:0 /W:0 /NFL /NDL /NJH /NJS | Out-Null
    if ($LASTEXITCODE -ge 8) { throw "Copy failed: $From -> $To (code $LASTEXITCODE)" }
}
$source = [IO.Path]::GetFullPath($SaveData).TrimEnd('\')
$data = Join-Path $run 'data'
Copy-Tree $source $data
foreach ($file in Get-ChildItem -LiteralPath $source -Recurse -File) {
    $relative = $file.FullName.Substring($source.Length).TrimStart('\')
    $copy = Join-Path $data $relative
    if (-not (Test-Path -LiteralPath $copy -PathType Leaf) -or (Get-FileHash -LiteralPath $file.FullName -Algorithm SHA256).Hash -ne (Get-FileHash -LiteralPath $copy -Algorithm SHA256).Hash) {
        throw "The copy of the save data is incomplete or differs: $relative"
    }
}
$feeder = Join-Path $run 'runtime'
if ($RenderPath -eq 'feeder') { Copy-Tree $runtime $feeder }
$menu = Join-Path $run 'settings.txt'
$lines = @("VICTORY_MENU_RENDER_PATH=$RenderPath", 'VICTORY_MENU_CONSOLE=series-x', 'VICTORY_MENU_RES=1440', 'VICTORY_MENU_DLSS=quality')
if ($NoFrameGen) { $lines += 'VICTORY_MENU_FRAMEGEN=0' } else { $lines += 'VICTORY_MENU_FRAMEGEN=4' }
[IO.File]::WriteAllLines($menu, $lines, [Text.UTF8Encoding]::new($false))
Write-Host "Run folder: $run"
if ($PrepareOnly) { Write-Host 'Prepared only; no game started.'; exit 0 }
$more = @{
    VICTORY_DIAG_SESSION = $run
    VICTORY_TIMELINE = "$schedule,$Frames,$(Join-Path $run 'timeline.json')"
}
if ($WakeDetail) { $more.VICTORY_WAKE_DIAG = '1' }
if ($FenceDetail) { $more.VICTORY_FENCE_DIAG = '1' }
if ($HostFenceDetail) { $more.VICTORY_HOST_FENCE_DIAG = '1' }
if ($FileTrace) {
    $more.VICTORY_FILE_TRACE = '1'; $more.VICTORY_FILE_TRACE_FILE = Join-Path $run 'file-trace.tsv'
    Write-Host "File accesses (paths, offsets, sizes only): $($more.VICTORY_FILE_TRACE_FILE)"
}
if ($SampleAll) { $more.VICTORY_SAMPLE_ALL = '1' }
if ($SampleTargets) {
    $targets = Join-Path $run 'target-thread-ids.txt'
    [IO.File]::Open($targets, [IO.FileMode]::CreateNew, [IO.FileAccess]::Write, [IO.FileShare]::ReadWrite).Dispose()
    $more.VICTORY_SAMPLE_TIDS_FILE = $targets
    if ($MonitorRegisters) { $more.VICTORY_SAMPLE_REGISTERS = '1' }
    Write-Host "Thread ids to sample (decimal, comma or space separated), written while the game runs: $targets"
    Write-Host 'An empty or invalid file samples no thread. Ids change with every start of the game.'
}
$cache = if ($CacheDir) { $CacheDir } else { Join-Path $run 'cache' }
$frameGen = -not $NoFrameGen
# The launcher runs as it does started by itself: it inherits this script's 'Stop', under which Windows
# PowerShell 5.1 ends it at the first line a program it starts writes to its error output (victory.exe's log).
$ErrorActionPreference = 'Continue'
& $play -Exe $GameExe -Build diag -SettingsFile $menu -Dlss quality -FrameGen:$frameGen -FrameGenX 4 -FgType dlss `
    -FeederDir $feeder -DataDir $data -CacheDir $cache -LogDir (Join-Path $run 'logs') -More $more
exit $LASTEXITCODE
