# Sweep of the wide pool benchmark: one process per (load, helper threads), because
# VICTORY_WIDE_THREADS is read once per process. Build the test binary first:
#   cargo test --release -p victory-gpu --lib --no-run
param(
    [string]$Exe = (Get-ChildItem D:\WORK\VIctory-NVIDIA\target\release\deps\victory_gpu-*.exe |
        Sort-Object LastWriteTime -Descending | Select-Object -First 1).FullName,
    [string]$Folder = 'D:\WORK\VIctory-NVIDIA\experiments\steal',
    # Modes compared, by name (see steal_bench.rs); empty: the benchmark's default four.
    [string]$Modes = ''
)
$ErrorActionPreference = 'Stop'
$csv = Join-Path $Folder 'bench_steal.csv'
Remove-Item $csv -ErrorAction SilentlyContinue

# What the numbers were measured on.
$cpu = (Get-CimInstance Win32_Processor).Name
$plan = (powercfg /getactivescheme) -join ' '
$ac = (Get-CimInstance Win32_Battery -ErrorAction SilentlyContinue).BatteryStatus
"date: $(Get-Date -Format s)`ncpu: $cpu`nlogical processors: $env:NUMBER_OF_PROCESSORS`npower plan: $plan`nbattery status (2 = on AC): $ac`nbinary: $Exe" |
    Set-Content (Join-Path $Folder 'machine.txt')

foreach ($load in 0, 8) {
    foreach ($threads in 1, 2, 4, 8, 16) {
        Write-Host "load=$load wide_threads=$threads $(Get-Date -Format T)"
        $env:VICTORY_BENCH_LOAD = $load
        $env:VICTORY_WIDE_THREADS = $threads
        $env:VICTORY_BENCH_CSV = $csv
        if ($Modes) { $env:VICTORY_BENCH_MODES = $Modes }
        & $Exe --ignored --nocapture steal_bench::steal_benchmark | Out-Null
        if ($LASTEXITCODE -ne 0) { throw "benchmark failed at load=$load threads=$threads" }
    }
}
Remove-Item Env:VICTORY_BENCH_LOAD, Env:VICTORY_WIDE_THREADS, Env:VICTORY_BENCH_CSV, Env:VICTORY_BENCH_MODES -ErrorAction SilentlyContinue
Write-Host "done: $csv"
