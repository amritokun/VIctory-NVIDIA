# One-click GTA VI on trustno1-coder/VIctory-NVIDIA (foxhound base): DLSS Super Resolution and frame
# generation (DLSS's on RTX 40 and later, AMD's FSR 3 on the cards before it).
# PLAY_FRAMEGEN.cmd runs this. What it does, in order:
#   1. finds the game folder (game_dir.txt in the repository folder, else a search of every drive)
#   2. backs up the saves (7952987A in the configured data directory) and checks every file by SHA-256
#   3. gets NVIDIA's DLSS files once (scripts\get-nvidia-sdks.ps1, from github.com/NVIDIA-RTX/Streamline)
#  3b. on a card without DLSS frame generation, gets AMD's FSR 3 files once (scripts\get-amd-fsr.ps1, from
#      github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK): the layer uses FSR 3 there, and without those
#      files frame generation stays off ("FRAME GEN OFF: AMD FSR 3 FILES NOT FOUND" on the start's notice)
#   4. starts scripts\play-foxhound.ps1, which builds the layer the first time (a few minutes)
# Modes: 1 Series X 1440p + DLSS Quality + frame generation 2x (default)
#        2 same without frame generation
#        3 Series S + DLSS Quality + frame generation 2x (faster, softer)
#        4 Series X 1440p + DLSS Performance + frame generation 2x
param(
    [ValidateSet('1', '2', '3', '4', '5', '6')][string]$Mode = '1',
    [string]$GameDir = '',
    [switch]$Check,
    [switch]$NoBackup,
    # 启用人脸网格重定位计算，修复人物只剩眼睛、牙齿而脸部网格缺失的问题。
    [switch]$FaceMeshFix
)
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'victory-protocol.ps1')
. (Join-Path $PSScriptRoot 'victory-i18n.ps1')
$repo = Split-Path $PSScriptRoot -Parent
$menuFile = if ($env:VICTORY_HOME) { Join-Path $env:VICTORY_HOME 'victory-settings.txt' } else { Join-Path $repo 'victory-settings.txt' }
$script:VictoryLanguage = Resolve-VictoryLanguage $menuFile

# 标题管线哈希：前者负责人脸网格重定位，后者负责热浪/折射。
# 默认启动为了性能会同时跳过两者；FaceMeshFix 只保留热浪跳过。
$FACE_MESH_RELOCATION_HASH = '02384a60fda6f2d0'
$HEAT_HAZE_HASH = '731a39171b568298'

# A game folder holds the executable and its data (a lone copy of the exe does not count).
function Test-GameDir([string]$d) {
    # -LiteralPath: folder names with [ ] (common in downloads) are not wildcard patterns.
    if (-not $d -or -not (Test-Path -LiteralPath (Join-Path $d 'game_scarlett_master.exe'))) { return $false }
    return (Test-Path -LiteralPath (Join-Path $d 'shaders.rpf')) -or (Test-Path -LiteralPath (Join-Path $d 'MicrosoftGame.config'))
}
function Find-GameDir {
    $txt = Join-Path $repo 'game_dir.txt'
    if (Test-Path -LiteralPath $txt) {
        $d = (Get-Content -LiteralPath $txt -Encoding UTF8 -TotalCount 1).Trim().Trim('"')
        if (Test-GameDir $d) { return $d }
    }
    foreach ($drive in (Get-PSDrive -PSProvider FileSystem | Where-Object { $null -ne $_.Free })) {
        $cands = @(Get-ChildItem -LiteralPath $drive.Root -Directory -ErrorAction SilentlyContinue)
        $cands += @($cands | ForEach-Object { Get-ChildItem -LiteralPath $_.FullName -Directory -ErrorAction SilentlyContinue })
        foreach ($c in $cands) { if (Test-GameDir $c.FullName) { return $c.FullName } }
    }
    return $null
}

if (-not $GameDir) { $GameDir = Find-GameDir }
if (-not (Test-GameDir $GameDir)) {
    Write-Host (Get-VictoryMessage framegen-game-folder)
    exit 1
}
$gameExe = Join-Path $GameDir 'game_scarlett_master.exe'

switch ($Mode) {
    '1' { $opts = @{ FrameGen = $true }; $what = (Get-VictoryMessage framegen-mode-1) }
    '2' { $opts = @{}; $what = (Get-VictoryMessage framegen-mode-2) }
    '3' { $opts = @{ SeriesS = $true; FrameGen = $true }; $what = (Get-VictoryMessage framegen-mode-3) }
    '4' { $opts = @{ Dlss = 'performance'; FrameGen = $true }; $what = (Get-VictoryMessage framegen-mode-4) }
    '5' { $opts = @{ SeriesS = $true; Dlss = 'performance'; FrameGen = $true; Fps = 1000 }; $what = (Get-VictoryMessage framegen-mode-5) }
    '6' { $opts = @{ Dlss = 'performance'; FrameGen = $true; Fps = 1000 }; $what = (Get-VictoryMessage framegen-mode-6) }
}
$sl = Join-Path $repo 'nvidia-sdk\Streamline\bin\x64'
$victory = Join-Path $repo 'target\release\victory.exe'
$fx = Join-Path $repo 'amd-sdk\FidelityFX\bin'

# DLSS frame generation is RTX 40 and later; before it the layer falls back to AMD's FSR 3 (2x at most),
# which needs AMD's own DLLs. The same test the layer makes (victory-gpu, streamline::dlss_framegen_card).
function Test-DlssFrameGenCard([string]$name) {
    if (-not $name) { return $false }
    $u = $name.ToUpperInvariant()
    if ($u -match 'QUADRO') { return $false }
    if ($u -match ' ADA|BLACKWELL|RTX PRO') { return $true }
    return [bool]($u -match 'RTX\s*(40|50)\d\d(?!\d)')
}
$gpuName = (Get-CimInstance Win32_VideoController -ErrorAction SilentlyContinue | Where-Object { $_.Name -match 'NVIDIA' } | Select-Object -First 1).Name
# Which frame generation is asked for: GTA6_FG_TYPE, then what was last chosen in the F1 menu, which wins
# because play-foxhound.ps1 reads that same file over anything passed to it.
$fgType = 'auto'
if ($env:GTA6_FG_TYPE -in 'auto', 'dlss', 'fsr') { $fgType = $env:GTA6_FG_TYPE }
if (Test-Path -LiteralPath $menuFile) {
    foreach ($line in Get-Content -LiteralPath $menuFile) {
        if ($line -match '^\s*VICTORY_MENU_FG_TYPE\s*=\s*(\w*)' -and $Matches[1] -in 'auto', 'dlss', 'fsr') { $fgType = $Matches[1] }
    }
}
# AMD's files are wanted when FSR 3 was chosen outright, or when auto has no DLSS frame generation to use.
$needsFsr = ($fgType -eq 'fsr') -or ($fgType -eq 'auto' -and $gpuName -and -not (Test-DlssFrameGenCard $gpuName))
$hasFsr = Test-Path (Join-Path $fx 'amd_fidelityfx_framegeneration_dx12.dll')
$fsrText = if ($hasFsr) {
    Get-VictoryMessage framegen-check-fsr-present @{path = $fx}
} elseif ($needsFsr) {
    Get-VictoryMessage framegen-check-fsr-required
} else {
    Get-VictoryMessage framegen-check-fsr-optional
}
$hags = (Get-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\GraphicsDrivers' -Name HwSchMode -ErrorAction SilentlyContinue).HwSchMode
$isWin11 = [Environment]::OSVersion.Version.Build -ge 22000
$hagsOn = ($hags -eq 2) -or ($null -eq $hags -and $isWin11)
$hagsOff = -not $hagsOn
$hagsText = if ($hags -eq 2) {
    Get-VictoryMessage rig-on
} elseif ($null -eq $hags -and $isWin11) {
    Get-VictoryMessage framegen-check-hags-default
} else {
    Get-VictoryMessage framegen-check-hags-off
}

if ($Check) {
    $dlssText = if (Test-Path (Join-Path $sl 'sl.interposer.dll')) { Get-VictoryMessage framegen-check-dlss-present } else { Get-VictoryMessage framegen-check-dlss-download }
    $gpuText = if ($gpuName) { $gpuName } else { Get-VictoryMessage framegen-check-no-nvidia }
    $buildText = if (Test-Path $victory) { Get-VictoryMessage framegen-check-built } else { Get-VictoryMessage framegen-check-build-required }
    Write-Host (Get-VictoryMessage framegen-check-repo @{path = $repo})
    Write-Host (Get-VictoryMessage framegen-check-game @{path = $gameExe})
    Write-Host (Get-VictoryMessage framegen-check-mode @{mode = $Mode; description = $what})
    Write-Host (Get-VictoryMessage framegen-check-dlss @{status = $dlssText})
    Write-Host (Get-VictoryMessage framegen-check-gpu @{gpu = $gpuText})
    Write-Host (Get-VictoryMessage framegen-check-fsr @{status = $fsrText})
    Write-Host (Get-VictoryMessage framegen-check-build @{status = $buildText})
    Write-Host (Get-VictoryMessage framegen-check-hags @{status = $hagsText})
    exit 0
}
if (Get-Process victory -ErrorAction SilentlyContinue) { Write-Host (Get-VictoryMessage framegen-already-running); exit 1 }

# 2. Saves backup, verified file by file.
if (-not $NoBackup) {
    # Ask the runner in the same working directory as play-foxhound so path overrides
    # and victory.toml select the same saves for backup and play.
    Push-Location $repo
    try {
        if (-not (Test-Path -LiteralPath $victory)) {
            cargo build --quiet --locked --release -p victory
            if ($LASTEXITCODE -ne 0) { throw (Get-VictoryMessage framegen-save-dir-error) }
        }
        $config = Get-VictoryConfig $victory $repo
        if (-not $config.data_dir) { throw (Get-VictoryMessage framegen-save-dir-error) }
        $src = $ExecutionContext.SessionState.Path.GetUnresolvedProviderPathFromPSPath(
            (Join-Path $config.data_dir '7952987A'))
    } finally { Pop-Location }
    if (Test-Path -LiteralPath $src) {
        $root = if (Test-Path 'D:\') { 'D:\victory-save-backups' } else { Join-Path $env:USERPROFILE 'victory-save-backups' }
        $dst = Join-Path $root ('7952987A-{0:yyyyMMdd-HHmmss}-before-nvidia' -f (Get-Date))
        New-Item -ItemType Directory -Force $root | Out-Null
        Copy-Item -LiteralPath $src -Destination $dst -Recurse -Force
        $files = @(Get-ChildItem -LiteralPath $src -Recurse -File -Force)
        $bad = 0
        foreach ($f in $files) {
            $t = Join-Path $dst $f.FullName.Substring($src.Length)
            try {
                if (-not (Test-Path -LiteralPath $t) -or (Get-FileHash -LiteralPath $f.FullName).Hash -ne (Get-FileHash -LiteralPath $t).Hash) { $bad++ }
            } catch { $bad++ }
        }
        if ($bad) { Write-Host (Get-VictoryMessage framegen-backup-invalid @{bad = $bad; total = $files.Count}); exit 1 }
        Write-Host (Get-VictoryMessage framegen-backup-complete @{path = $dst; count = $files.Count})
    }
}

# 3. NVIDIA's DLSS and frame generation files, once.
if (-not (Test-Path (Join-Path $sl 'sl.interposer.dll'))) {
    Write-Host (Get-VictoryMessage framegen-nvidia-download)
    try { & (Join-Path $PSScriptRoot 'get-nvidia-sdks.ps1') }
    catch { Write-Host (Get-VictoryMessage framegen-nvidia-download-error @{error = $_.Exception.Message}) }
}
# 3b. AMD's FSR 3 files, once, where frame generation would use them: a card before RTX 40, or FSR 3 chosen
# in the F1 menu. They are AMD's own, under AMD's licence, and each is checked against the SHA-256 of the
# copy this fork was tested with (scripts\get-amd-fsr.ps1).
if ($opts.FrameGen -and $needsFsr -and -not $hasFsr) {
    if ($fgType -eq 'fsr') {
        Write-Host (Get-VictoryMessage framegen-amd-download-fsr)
    } else {
        Write-Host (Get-VictoryMessage framegen-amd-download-card @{gpu = $gpuName})
    }
    try {
        & (Join-Path $PSScriptRoot 'get-amd-fsr.ps1')
        $hasFsr = Test-Path (Join-Path $fx 'amd_fidelityfx_framegeneration_dx12.dll')
    } catch { Write-Host (Get-VictoryMessage framegen-amd-download-error @{error = $_.Exception.Message}) }
    if (-not $hasFsr) { Write-Host (Get-VictoryMessage framegen-amd-files-missing @{path = $fx}) }
}
if ($hagsOff) { Write-Host (Get-VictoryMessage framegen-hags-required) }

# 4. Start (play-foxhound.ps1 builds target\release\victory.exe the first time).
if (-not (Test-Path $victory)) { Write-Host (Get-VictoryMessage framegen-first-build) }
Write-Host (Get-VictoryMessage framegen-start @{mode = $what})
Write-Host (Get-VictoryMessage framegen-shortcuts)
$env:VICTORY_GAME_DIR = $GameDir
$ErrorActionPreference = 'Continue'
# foxhound reads these but play-foxhound.ps1 does not set them: AnyXboxX's worker pools for 16/24+ logical CPUs
# (measured on an RTX 4070 SUPER: heavy scenes +22-29 %) and Vice-Tay's placed order. GTA6_NO_TUNE=1: leave them out.
$cpus = [Environment]::ProcessorCount
$more = @{ VICTORY_PLACED_ORDER = '1' }
if ($cpus -ge 24) { $more.VICTORY_THIN_THREADS = '12'; $more.VICTORY_UNDER_THREADS = '8'; $more.VICTORY_LAND_THREADS = '8' }
elseif ($cpus -ge 16) { $more.VICTORY_THIN_THREADS = '12'; $more.VICTORY_UNDER_THREADS = '8'; $more.VICTORY_LAND_THREADS = '6' }
# Extreme: the landing pool sat full at 8 (x6.1-6.6 of 8 in AnyXboxX's heavy scenes), one more pipeline worker.
if (($Mode -in @('5', '6')) -and $cpus -ge 24) { $more.VICTORY_LAND_THREADS = '12'; $more.VICTORY_PIPELINE_WORKERS = '4' }
if ($env:GTA6_NO_TUNE -eq '1') { $more = @{}; Write-Host (Get-VictoryMessage framegen-defaults) }
else { Write-Host (Get-VictoryMessage framegen-tuning @{cpus = $cpus; values = (($more.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Name)=$($_.Value)" }) -join ' ')}) }
if ($FaceMeshFix) {
    $more.VICTORY_LEAVE_OUT = $HEAT_HAZE_HASH
    Write-Host (Get-VictoryMessage framegen-faces-fix @{hash = $FACE_MESH_RELOCATION_HASH})
}
$opts.More = $more
# RTX 50 cards do multi frame generation: 4x there (the layer asks the driver and gives no more than it does).
# GTA6_FRAMEGEN_X=2..6 overrides. RTX 40 stays at 2x, and FSR 3 gives 2x whatever is asked.
$opts.FgType = $fgType
if ($opts.FrameGen) {
    if ($env:GTA6_FRAMEGEN_X -match '^[2-6]$') { $opts.FrameGenX = [int]$env:GTA6_FRAMEGEN_X }
    elseif ($gpuName -match 'RTX\s*50\d\d') { $opts.FrameGenX = 4 }
    $fgx = if ($opts.FrameGenX) { $opts.FrameGenX } else { 2 }
    if ($needsFsr) { $fgx = 2 }
    $fgKind = if ($needsFsr) { 'AMD FSR 3' } else { 'DLSS' }
    Write-Host (Get-VictoryMessage framegen-gpu-info @{gpu = $gpuName; type = $fgKind; rate = $fgx})
}
if ($Mode -in @('5', '6')) {
    # Raise the game to High priority once it is up (the submitting thread is the limit).
    $null = Start-Job -ArgumentList $repo -ScriptBlock {
        param($r)
        $end = (Get-Date).AddMinutes(15)
        while ((Get-Date) -lt $end) {
            $p = Get-Process victory -ErrorAction SilentlyContinue | Where-Object { $_.Path -like "$r*" }
            if ($p) { $p | ForEach-Object { $_.PriorityClass = 'High' }; break }
            Start-Sleep -Seconds 2
        }
    }
    Write-Host (Get-VictoryMessage framegen-high-priority)
}
& (Join-Path $PSScriptRoot 'play-foxhound.ps1') -Exe $gameExe -Build release @opts
