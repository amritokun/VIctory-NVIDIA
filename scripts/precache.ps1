# Precaching for VILauncher (and any start of this fork): every shader of the title translated and the
# pipelines earlier runs wrote down built, into the folder the runs read (VICTORY_SHADER_CACHE_DIR), with the
# same victory.exe the game runs with. The NVIDIA driver keeps pipelines by program path, so pipelines built
# by another copy of victory.exe are built again by the game's.
#
#   PRECACHE.cmd                         game folder from game_dir.txt (asked once), victory.exe found by itself
#   PRECACHE.cmd -GameDir 'E:\Game'      that game folder
#   PRECACHE.cmd -Exe 'C:\...\victory.exe' -CacheDir 'D:\VictoryCache'
#
# Run it with the game closed. What is done is kept: stopped (close the window), the next run goes on from there.
param(
    [string]$GameDir = '',
    [string]$Exe = '',
    [string]$CacheDir = 'C:\VictoryCache'
)
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$gameExeName = 'game_scarlett_master.exe'

# The game folder: given, else the first line of game_dir.txt here, else asked (and saved there).
$txt = Join-Path $repo 'game_dir.txt'
if (-not $GameDir -and (Test-Path $txt)) { $GameDir = (Get-Content $txt -Encoding UTF8 -TotalCount 1).Trim().Trim('"') }
if (-not $GameDir -or -not (Test-Path (Join-Path $GameDir $gameExeName))) {
    $GameDir = (Read-Host "Folder with $gameExeName (for example E:\GTA6\Grand Theft Auto VI\Game)").Trim().Trim('"')
    if (-not (Test-Path (Join-Path $GameDir $gameExeName))) { Write-Host "No $gameExeName in $GameDir."; exit 1 }
    Set-Content -Path $txt -Value $GameDir -Encoding UTF8
}

# victory.exe: given, else the newest VILauncher built, else this repository's own build.
if (-not $Exe) {
    $vil = Join-Path $env:LOCALAPPDATA 'VILauncher'
    if (Test-Path $vil) {
        $found = Get-ChildItem -Path $vil -Recurse -Filter 'victory.exe' -File -ErrorAction SilentlyContinue |
            Sort-Object LastWriteTime -Descending | Select-Object -First 1
        if ($found) { $Exe = $found.FullName }
    }
}
if (-not $Exe) {
    foreach ($p in @('target\release\victory.exe', 'target\native\victory.exe')) {
        $c = Join-Path $repo $p
        if (Test-Path $c) { $Exe = $c; break }
    }
}
if (-not $Exe -or -not (Test-Path $Exe)) {
    Write-Host 'No victory.exe found: play once with VILauncher (it builds it), or give -Exe <path to victory.exe>.'
    exit 1
}

Write-Host "victory.exe : $Exe"
Write-Host "game        : $GameDir"
Write-Host "cache       : $CacheDir (VICTORY_SHADER_CACHE_DIR: put the same line in VILauncher's switches)"
Write-Host ''
$env:VICTORY_SHADER_CACHE_DIR = $CacheDir
$env:VICTORY_GAME_DIR = $GameDir
$began = Get-Date
& $Exe preload $GameDir
$code = $LASTEXITCODE
$minutes = [math]::Round(((Get-Date) - $began).TotalMinutes, 1)
Write-Host ''
if ($code -eq 0) { Write-Host "Precaching done in $minutes min." }
else { Write-Host "Precaching stopped (exit code $code) after $minutes min; what it did is kept." }
exit $code
