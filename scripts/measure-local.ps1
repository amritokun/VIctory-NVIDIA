# Build, test and measure a local run. Use a separate profile for each A/B variant.
[CmdletBinding()]
param(
    [string]$ProjectRoot = (Split-Path $PSScriptRoot -Parent),
    [string]$GameExe,
    [string]$ProfileRoot,
    [string]$StreamlineDir,
    [ValidateSet('release', 'diag')][string]$Build = 'diag',
    [switch]$Compile,
    [string]$TestPackage,
    [string]$TestFilter,
    [switch]$NoRun,
    [ValidateRange(1, 3600)][int]$Seconds = 120,
    [ValidateRange(256, 16384)][int]$MinCommitMiB = 1500,
    [ValidateRange(256, 16384)][int]$MinRamMiB = 1800,
    [hashtable]$More = @{}
)

$ErrorActionPreference = 'Stop'
$project = (Resolve-Path -LiteralPath $ProjectRoot).ProviderPath
$binary = Join-Path $project "target\$Build\victory.exe"
if (-not $NoRun) {
    if (-not $GameExe -or -not $ProfileRoot) { throw 'Informe GameExe e ProfileRoot para executar.' }
    $game = (Resolve-Path -LiteralPath $GameExe).ProviderPath
    $testProfile = [IO.Path]::GetFullPath($ProfileRoot)
    $gameDir = Split-Path $game -Parent
    if ($testProfile.Equals($gameDir, [StringComparison]::OrdinalIgnoreCase) -or
        $testProfile.StartsWith($gameDir + '\', [StringComparison]::OrdinalIgnoreCase)) {
        throw 'Use um perfil fora da instalação do jogo.'
    }
    if ($StreamlineDir) { $StreamlineDir = (Resolve-Path -LiteralPath $StreamlineDir).ProviderPath }
}
if (($Compile -or $TestPackage -or -not $NoRun) -and (Get-Process victory -ErrorAction SilentlyContinue)) {
    throw 'Já existe uma execução do VIctory.'
}

Push-Location $project
try {
    if ($Compile) {
        if ($Build -eq 'diag') { cargo build --locked --profile diag -p victory --features diagnostics }
        else { cargo build --locked --release -p victory }
        if ($LASTEXITCODE) { throw "Compilação falhou: $LASTEXITCODE" }
    }
    if ($TestPackage) {
        $testArgs = @('test', '--locked', '--profile', $Build, '-p', $TestPackage)
        if ($Build -eq 'diag') { $testArgs += @('--features', 'diagnostics') }
        if ($TestFilter) { $testArgs += $TestFilter }
        & cargo @testArgs
        if ($LASTEXITCODE) { throw "Teste falhou: $LASTEXITCODE" }
    }
} finally { Pop-Location }
if ($NoRun) { return }
if (-not (Test-Path -LiteralPath $binary -PathType Leaf)) { throw "Build ausente: $binary" }

$run = Join-Path $testProfile ('runs\' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
$local = Join-Path $run 'localappdata'
New-Item -ItemType Directory -Path $local -Force | Out-Null
$samples = Join-Path $run 'metrics.csv'
$switches = @{}
foreach ($key in $More.Keys) { $switches[$key] = $More[$key] }
if (-not $switches.ContainsKey('VICTORY_LOG')) {
    $switches.VICTORY_LOG = 'warn,victory_gpu::host=info,victory_gpu::copystat=info,victory_gpu::pipeline=info,victory_gpu::streamline=info'
    if ($switches.VICTORY_XMEM_TELEMETRY -eq '1') {
        $switches.VICTORY_LOG += ',victory_hle::modules::xmem::telemetry=info'
    }
}
$switches.VICTORY_CACHE_DIR = Join-Path $testProfile 'cache'
$switches.VICTORY_DATA_DIR = Join-Path $testProfile 'data'
$started = Get-Date
$job = Start-Job -ScriptBlock {
    param($project, $game, $local, $build, $streamline, $switches)
    $env:LOCALAPPDATA = $local
    if ($streamline) { $env:VICTORY_STREAMLINE_DIR = $streamline }
    & (Join-Path $project 'scripts\play-foxhound.ps1') -Exe $game -Build $build -More $switches | Out-Null
    [pscustomobject]@{ launcherExitCode = $LASTEXITCODE }
} -ArgumentList $project, $game, $local, $Build, $StreamlineDir, $switches

$reason = 'tempo de teste atingido'
try {
    while ($job.State -in 'NotStarted', 'Running' -and ((Get-Date) - $started).TotalSeconds -lt $Seconds) {
        $process = Get-Process victory -ErrorAction SilentlyContinue |
            Where-Object { $_.Path -eq $binary -and $_.StartTime -ge $started } |
            Select-Object -First 1
        if ($process) {
            $memory = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory
            $commit = [int](($memory.CommitLimit - $memory.CommittedBytes) / 1MB)
            $gpu = if (Get-Command nvidia-smi -ErrorAction SilentlyContinue) {
                & nvidia-smi --query-gpu=memory.used,utilization.gpu --format=csv,noheader,nounits
            }
            [pscustomobject]@{
                seconds = [int]((Get-Date) - $started).TotalSeconds
                title = $process.MainWindowTitle
                residentMiB = [int]($process.WorkingSet64 / 1MB)
                privateMiB = [int]($process.PrivateMemorySize64 / 1MB)
                commitFreeMiB = $commit
                ramFreeMiB = $memory.AvailableMBytes
                cpuSeconds = $process.CPU
                gpuVramMiBAndUtilPct = $gpu -join '; '
            } | Export-Csv -LiteralPath $samples -NoTypeInformation -Append
            if ($commit -lt $MinCommitMiB -or $memory.AvailableMBytes -lt $MinRamMiB) {
                $reason = 'pressão de memória'
                break
            }
        }
        Start-Sleep -Milliseconds 650
    }
    if ($reason -eq 'tempo de teste atingido' -and $job.State -notin 'NotStarted', 'Running') {
        $reason = "launcher finalizado ($($job.State))"
    }
} finally {
    Get-Process victory -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $binary -and $_.StartTime -ge $started } |
        Stop-Process -Force -ErrorAction SilentlyContinue
    Wait-Job $job -Timeout 8 | Out-Null
    $launcherResult = Receive-Job $job -ErrorAction Continue
    Remove-Job $job -Force
}

$log = Get-ChildItem -LiteralPath (Join-Path $local 'victory\logs') -Filter '*.log' -ErrorAction SilentlyContinue |
    Sort-Object LastWriteTime -Descending | Select-Object -First 1
if ($log) {
    $pattern = 'builder runs|builder stays off|builder rests|host memory pressure|pressure trim retired|shared with the card|CPU mirrors in pageable|DLSS per frame|XMem request telemetry|copystat: memory:|memory map (baseline|rising|near-pressure)|commit census requested|D3D12 allocation census|D3D12 shared pool|sized window reuse|unhandled exception|device removed'
    $filtered = Join-Path $run 'events.log'
    Select-String -LiteralPath $log.FullName -Pattern $pattern | ForEach-Object Line |
        Set-Content -LiteralPath $filtered -Encoding utf8
    [pscustomobject]@{ reason = $reason; exitCode = $launcherResult.launcherExitCode; metrics = $samples; events = $filtered; log = $log.FullName }
} else {
    [pscustomobject]@{ reason = $reason; exitCode = $launcherResult.launcherExitCode; metrics = $samples }
}
