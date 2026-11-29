# A/B test launcher for the VIctory-NVIDIA release (Claude, 2026-11-29).
# Starts D:\GTA6.Xbox.v1.0.2.1-CYBERLEEK\victory.exe with one test variant, WITHOUT keeping any change:
# your F1 settings file is backed up first and put back as soon as the game closes.
#
#   .\ab-test.ps1 -Variant A     Series X, DLSS Quality, DLSS frame generation 2x            (settings only)
#   .\ab-test.ps1 -Variant B     A + write-combined buffers read by the card directly        (VICTORY_WC_BAR=1)
#   .\ab-test.ps1 -Variant C     B + 1 GB of game-memory windows read by the card directly  (VICTORY_WINDOWS_BAR_MB=1024)
#   .\ab-test.ps1 -Variant E     A + skip the ~7,700 refreshes a frame known to copy nothing, earlier (VICTORY_FLUSH_SIFT, FRONT_SIFT, NEW_BATCH)
#   .\ab-test.ps1 -Variant D     A with frame generation off (reference: the base frame rate without it)
#   .\ab-test.ps1 -Variant A -Look L1    + lighting look L1 (or L2); -Dev uses Claude's build with GTA V keys; -Diag its diagnostics build (slower; logs why draws are dropped)
#   .\ab-test.ps1 -Variant A -Extra 'VICTORY_X=1','VICTORY_Y=2'    any extra switches
#
# Play the same spot for about a minute each time, then close the game and run .\ab-report.ps1.
param([ValidateSet('A', 'B', 'C', 'D', 'E')][string]$Variant = 'A', [string[]]$Extra = @(), [ValidateSet('', 'L1', 'L2')][string]$Look = '', [switch]$Dev, [switch]$Diag)
$ErrorActionPreference = 'Stop'
$game = 'D:\GTA6.Xbox.v1.0.2.1-CYBERLEEK'
if ($Diag) { $Dev = $true }
$victory = if ($Diag) { Join-Path $PSScriptRoot 'builds\victory-diag.exe' } elseif ($Dev) { Join-Path $PSScriptRoot 'builds\victory-dev.exe' } else { Join-Path $game 'victory.exe' }
$settings = Join-Path $env:LOCALAPPDATA 'victory\victory-settings.txt'
$backup = Join-Path $env:LOCALAPPDATA 'victory\victory-settings.before-ab-test.txt'

if (Get-Process victory -ErrorAction SilentlyContinue) { Write-Host 'The game is running: close it first.'; exit 1 }
if (Test-Path $backup) {
    # A previous test did not get to put the settings back (PC off, crash): do it now.
    Copy-Item $backup $settings -Force; Remove-Item $backup
    Write-Host 'Put back the settings an earlier test left behind.'
}
Copy-Item $settings $backup -Force

# The variant's F1 values over yours (console, DLSS, frame generation); everything else stays as you saved it.
$want = [ordered]@{ VICTORY_MENU_CONSOLE = 'series-x'; VICTORY_MENU_DLSS = 'quality'; VICTORY_MENU_FG_TYPE = 'dlss'; VICTORY_MENU_FRAMEGEN = '2' }
if ($Variant -eq 'D') { $want.VICTORY_MENU_FRAMEGEN = '0' }
$lines = Get-Content $settings | Where-Object { $_ -notmatch ('^(' + (($want.Keys) -join '|') + ')=') }
$lines += $want.GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" }
$lines | Set-Content $settings

$sets = @()
# (VICTORY_WC_BAR=1 needs VICTORY_WC_NO_BACK=1, which the release sets; never WC_BAR=2: black cutscenes.)
if ($Variant -in 'B', 'C') { $sets += 'VICTORY_WC_BAR=1' }
if ($Variant -eq 'E') { $sets += 'VICTORY_FLUSH_SIFT=1', 'VICTORY_FRONT_SIFT=1', 'VICTORY_NEW_BATCH=1' }
if ($Variant -eq 'C') { $sets += 'VICTORY_WINDOWS_BAR_MB=1024' }
# Lighting looks (no ray tracing): L1 stops the stand-in light feeding back into itself;
# L2 = L1 + less fill, deeper corners, less haze, no acid-green spikes.
if ($Look -in 'L1', 'L2') { $sets += 'VICTORY_AMBIENT_ONCE=1' }
if ($Look -eq 'L2') { $sets += 'VICTORY_AMBIENT=0.65', 'VICTORY_AMBIENT_SHADE=1.5,1.0', 'VICTORY_AMBIENT_AIR=0.6', 'VICTORY_AMBIENT_CHROMA_SCRUB=1' }
if ($Dev) { $sets += 'VICTORY_KEYS=gtav' }
$sets += $Extra
$argv = @('play', (Join-Path $game 'game_scarlett_master.exe'))
foreach ($s in $sets) { $argv += '--set'; $argv += $s }
"$(Get-Date -Format s) variant $Variant switches: $($sets -join ' ')" | Add-Content (Join-Path $PSScriptRoot 'ab-runs.txt')
Write-Host "Variant $Variant ($($sets -join ' ')). Play the same spot for about a minute, then close the game."
try {
    Push-Location $game
    & $victory @argv
    # The layer may start the game again (warm-up): wait until no victory.exe is left.
    do { Start-Sleep 3 } while (Get-Process victory -ErrorAction SilentlyContinue)
} finally {
    Pop-Location
    Copy-Item $backup $settings -Force; Remove-Item $backup
    Write-Host 'Your F1 settings are back as they were.'
}
