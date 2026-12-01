# Crash diagnosis run: the launcher's own settings, on the diagnostics build, with device-removed data
# (VICTORY_D3D12_DRED) so that a "GPU device removed" crash names the command list and the faulting address.
# Slower than the normal build. Opened by Diagnostic-Crash.cmd.
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$diag = Join-Path $repo 'target\diag\victory.exe'
if (-not (Test-Path $diag)) {
    Write-Host 'Building the diagnostics version (a few minutes)...'
    Push-Location $repo; cargo build --locked --profile diag -p victory --features diagnostics; Pop-Location
}
$lines = & (Join-Path $PSScriptRoot 'launcher-pc.ps1') -Lines
$exe = ($lines | Select-String "-Exe '([^']+)'").Matches[0].Groups[1].Value
$shaders = Join-Path (Split-Path $exe) 'shaders.rpf'
$link = Get-Item $shaders -Force -ErrorAction SilentlyContinue
if ($link -and $link.LinkType) { $shaders = @($link.Target)[0] }
$env:VICTORY_GAME_DIR = Split-Path $exe
Write-Host 'Preparing shaders and pipelines for the diagnostics version...'
Push-Location $repo
& $diag shaders $shaders | Select-Object -Last 2
& $diag warm --used | Select-Object -Last 2
Pop-Location
$lines = @($lines | ForEach-Object { if ($_ -match 'play-foxhound') { $_ -replace ' -More \$more', ' -Build diag -More $more' } else { $_ } })
$lines = @($lines[0..($lines.Count - 2)]) + "`$more.VICTORY_D3D12_DRED = '1'" + $lines[-1]
Write-Host ($lines -join "`n")
# The game writes warnings on its error stream; with 'Stop' Windows PowerShell 5.1 turns the first one into an
# error that ends the script.
$ErrorActionPreference = 'Continue'
Invoke-Expression ($lines -join "`n")
