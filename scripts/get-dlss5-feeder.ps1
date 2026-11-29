# Sets up the folder for F1's RENDER PATH = DLSS5 FEEDER EXPERIMENTAL (scripts\play-foxhound.ps1): ReShade 6.8.0
# (add-on build) as dxgi.dll, DLSS5-Feeder 2.0.0 and the RenoDX DLSS 5 consumer 8.5.0-rc10, each from its own
# authors' release, unchanged, plus this repository's settings for them (experiment-feeder-templates\).
# Get-DLSS5-Feeder.cmd in the repository's folder runs this.
#
# Every download is checked against the SHA-256 written below before anything is taken from it, and every file
# taken from it again before it is put in place; a difference stops the script. Nothing downloaded is run: the
# ReShade installer is read as the zip it carries, never started.
#
# NVIDIA's DLSS 5 model (nvngx_dlssnr.dll) is not downloaded: it is NVIDIA's, and you supply it yourself
# (-NeuralRuntime <file>, else it is looked for in the Streamline folder). It is used only with a valid
# Authenticode signature of NVIDIA Corporation. None of these files are, or may be, part of this repository.
param(
    # The feeder's folder: -To, else VICTORY_FEEDER_DIR, else experiment-feeder\runtime here (git-ignored).
    [string]$To = '',
    # NVIDIA's nvngx_dlssnr.dll, if it is not in the Streamline folder.
    [string]$NeuralRuntime = '',
    # Replace ReShade.ini, ReShadePreset.ini and dlss5-feed.cfg if they are there already (by default they are
    # kept: they hold what you changed in the overlay).
    [switch]$ResetConfig,
    # Keep the downloaded archives (in .downloads in the feeder's folder) after the files are taken out.
    [switch]$KeepDownloads
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'   # Invoke-WebRequest's progress bar makes it many times slower
[Net.ServicePointManager]::SecurityProtocol = [Net.ServicePointManager]::SecurityProtocol -bor [Net.SecurityProtocolType]::Tls12
Add-Type -AssemblyName System.IO.Compression

$repo = (Resolve-Path (Join-Path $PSScriptRoot '..')).Path
$dir = if ($To) { $To } elseif ($env:VICTORY_FEEDER_DIR) { $env:VICTORY_FEEDER_DIR } else { Join-Path $repo 'experiment-feeder\runtime' }
$dir = [IO.Path]::GetFullPath($dir)
$downloads = Join-Path $dir '.downloads'
$templates = Join-Path $repo 'experiment-feeder-templates'

# What is fetched: each archive by its address and digest, and what is taken out of it (path in the archive ->
# path in the feeder's folder, digest). The digests are the ones the DLSS AiO Swapper pins for the same releases
# (its components.js, feeder-release.js, renodx-release.js, component-pins.js).
$archives = @(
    @{
        Name = 'ReShade 6.8.0 (add-on build), reshade.me'
        File = 'ReShade_Setup_6.8.0_Addon.exe'
        Url = 'https://reshade.me/downloads/ReShade_Setup_6.8.0_Addon.exe'
        Sha256 = 'afe4c8f13048306307983b8b3d41d5bf00a86820440b0e57dea10950e1176445'
        # The installer carries its files as a zip appended to the program.
        Take = @(@{ From = 'ReShade64.dll'; To = 'dxgi.dll'; Sha256 = '0cee63f9c9f13f3ac909c5b4903f4dbb4b719a7ab3b4f13b0deaf83c814b94f7' })
    },
    @{
        Name = 'DLSS5-Feeder 2.0.0, github.com/jlrouzies-fr/DLSS5-Feeder'
        File = 'DLSS5-Feeder-2.0.0.zip'
        Url = 'https://github.com/jlrouzies-fr/DLSS5-Feeder/releases/download/v2.0.0/DLSS5-Feeder-2.0.0.zip'
        Sha256 = 'fa41fe2c5d3da803688775b802dc373a922daab0e721c8154a17066fcdd62584'
        Take = @(
            @{ From = 'dlss5-feed.addon64'; To = 'dlss5-feed.addon64'; Sha256 = 'd2b940c7617f8bc418ee0b02d3aed28cfd58e44e6095f0f862b6ff96a4388ffa' },
            @{ From = 'reshade-shaders/Shaders/DLSS5_Feed.fx'; To = 'reshade-shaders\Shaders\DLSS5_Feed.fx'; Sha256 = '72f537693374f5d2f63900cccb1cf48dd067dde3ef982c94086c8801448d5f6d' }
        )
    },
    @{
        Name = 'RenoDX DLSS 5 consumer 8.5.0-rc10, github.com/RankFTW/rhi-repo'
        File = 'renodx-dlss5_8.5.0-rc10.zip'
        Url = 'https://github.com/RankFTW/rhi-repo/releases/download/renodx-dlss5-8.5.0-rc10/renodx-dlss5_8.5.0-rc10.zip'
        Sha256 = 'a745040cb2e93e3a1500a6c5a322972acc4c5c667108fcea31c748285d6364a9'
        Take = @(@{ From = 'renodx-dlss5.addon64'; To = 'renodx-dlss5.addon64'; Sha256 = 'dcd93881e976ad033d83c2bb01f4bc3e4ddc59c15fe0dd4ca165bc5fc7d1ac68' })
    }
)
# Single files at a fixed commit: ReShade's own shader headers the Feeder's shader includes, and its licence.
$singles = @(
    @{ To = 'reshade-shaders\Shaders\ReShade.fxh'; Url = 'https://raw.githubusercontent.com/crosire/reshade-shaders/ee30868391d4ad103db60489820102d8fd40e3c1/Shaders/ReShade.fxh'; Sha256 = '6dabfbbaf968c3871905d2ea17f96572ff7b1cec01310b5d0e5252b66b30174f' },
    @{ To = 'reshade-shaders\Shaders\ReShadeUI.fxh'; Url = 'https://raw.githubusercontent.com/crosire/reshade-shaders/ee30868391d4ad103db60489820102d8fd40e3c1/Shaders/ReShadeUI.fxh'; Sha256 = '78adf672df47460297eb9fe6dd238d2aafa24510b52b84feb1a745dff70eb901' },
    @{ To = 'licenses\DLSS5-Feeder-LICENSE.txt'; Url = 'https://raw.githubusercontent.com/jlrouzies-fr/DLSS5-Feeder/v2.0.0/LICENSE'; Sha256 = '6562d5a5e3d7534711e34f4b34335f23f067acc839ae5274c1250bf5f4654b8b' }
)
# The repository's settings for them (text; .txt in the repository, whose policy takes no .ini or .cfg).
$configs = @(
    @{ From = 'ReShade.ini.txt'; To = 'ReShade.ini'; Crlf = $true },
    @{ From = 'ReShadePreset.ini.txt'; To = 'ReShadePreset.ini'; Crlf = $false },
    @{ From = 'dlss5-feed.cfg.txt'; To = 'dlss5-feed.cfg'; Crlf = $false }
)

function Get-Sha256([string]$Path) { (Get-FileHash -LiteralPath $Path -Algorithm SHA256).Hash.ToLowerInvariant() }
function Get-BytesSha256([byte[]]$Bytes) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { -join ($sha.ComputeHash($Bytes) | ForEach-Object { $_.ToString('x2') }) } finally { $sha.Dispose() }
}

# One file from a URL (curl's progress line where Windows has curl), then its digest; a wrong one is deleted.
function Get-Checked([string]$Url, [string]$Path, [string]$Sha256) {
    if ((Test-Path -LiteralPath $Path -PathType Leaf) -and (Get-Sha256 $Path) -eq $Sha256) { return }
    New-Item -ItemType Directory -Force (Split-Path $Path) | Out-Null
    $part = "$Path.part"
    if (Get-Command curl.exe -ErrorAction SilentlyContinue) {
        & curl.exe --location --fail --silent --show-error --progress-bar --output $part $Url
        if ($LASTEXITCODE -ne 0) { Remove-Item -LiteralPath $part -ErrorAction SilentlyContinue; throw "could not get $Url" }
    } else {
        Invoke-WebRequest -Uri $Url -OutFile $part -UseBasicParsing -ErrorAction Stop
    }
    $got = Get-Sha256 $part
    if ($got -ne $Sha256) {
        Remove-Item -LiteralPath $part -Force -ErrorAction SilentlyContinue
        throw "SHA-256 of $Url is $got, not ${Sha256}: not used. Stopped."
    }
    Move-Item -LiteralPath $part -Destination $Path -Force
}

# The zip in a file: a plain zip, or one appended to a program (ReShade's installer). Its start is found from its
# end record, so the bytes before it are never looked at, let alone run.
function Open-Zip([string]$Path) {
    $bytes = [IO.File]::ReadAllBytes($Path)
    $end = -1
    for ($i = $bytes.Length - 22; $i -ge [Math]::Max(0, $bytes.Length - 65557); $i--) {
        if ($bytes[$i] -eq 0x50 -and $bytes[$i + 1] -eq 0x4b -and $bytes[$i + 2] -eq 5 -and $bytes[$i + 3] -eq 6) { $end = $i; break }
    }
    if ($end -lt 0) { throw "$Path holds no zip" }
    $dirSize = [BitConverter]::ToUInt32($bytes, $end + 12)
    $dirAt = [BitConverter]::ToUInt32($bytes, $end + 16)
    # Offsets counted from the zip's own start (appended) or from the file's (a plain zip): either way the
    # central directory ends where the end record begins.
    $start = [long]$end - $dirSize - $dirAt
    if ($start -lt 0) { throw "${Path}: the zip's directory does not fit" }
    $stream = [IO.MemoryStream]::new($bytes, [int]$start, [int]($bytes.Length - $start), $false)
    [IO.Compression.ZipArchive]::new($stream, [IO.Compression.ZipArchiveMode]::Read)
}

# The one entry whose path ends in $Name (archives differ in their top folder).
function Read-Entry($Zip, [string]$Name) {
    $want = $Name.Replace('\', '/')
    $found = @($Zip.Entries | Where-Object { $p = $_.FullName.Replace('\', '/'); $p -eq $want -or $p.EndsWith("/$want") })
    if ($found.Count -ne 1) { throw "$($found.Count) entries named $Name in the archive (one expected)" }
    $in = $found[0].Open()
    try { $m = [IO.MemoryStream]::new(); $in.CopyTo($m); , $m.ToArray() } finally { $in.Dispose() }
}

# Bytes put in place only after their digest matched; written beside, then moved over.
function Write-Checked([byte[]]$Bytes, [string]$Rel, [string]$Sha256) {
    $got = Get-BytesSha256 $Bytes
    if ($got -ne $Sha256) { throw "SHA-256 of $Rel is $got, not ${Sha256}: not used. Stopped." }
    $path = Join-Path $dir $Rel
    New-Item -ItemType Directory -Force (Split-Path $path) | Out-Null
    [IO.File]::WriteAllBytes("$path.part", $Bytes)
    Move-Item -LiteralPath "$path.part" -Destination $path -Force
    Write-Host ("  {0}  {1:N1} MB  sha256 ok" -f $Rel, ($Bytes.Length / 1MB))
}

# NVIDIA's own file: a valid Authenticode signature whose signer is NVIDIA Corporation, else nothing is copied.
function Test-NvidiaSigned([string]$Path) {
    $sig = Get-AuthenticodeSignature -LiteralPath $Path
    $who = if ($sig.SignerCertificate) { $sig.SignerCertificate.Subject } else { '' }
    [pscustomobject]@{ Ok = ($sig.Status -eq 'Valid' -and $who -match '(^|,\s*)O=NVIDIA Corporation(,|$)'); Status = $sig.Status; Signer = $who }
}

Write-Host "DLSS5 feeder for F1 > RENDER PATH, into $dir"
# NVIDIA's DLSS 5 model first: without it there is nothing to set up for.
$streamlineDirs = @($env:VICTORY_STREAMLINE_DIR, (Join-Path $repo 'nvidia-sdk\Streamline\bin\x64'),
    (Join-Path $(if ($env:VICTORY_HOME) { $env:VICTORY_HOME } else { Join-Path $env:LOCALAPPDATA 'victory' }) 'nvidia-sdk\Streamline\bin\x64')) |
    Where-Object { $_ }
$neural = if ($NeuralRuntime) { $NeuralRuntime } else {
    $streamlineDirs | ForEach-Object { Join-Path $_ 'nvngx_dlssnr.dll' } | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
}
if (-not $neural -or -not (Test-Path -LiteralPath $neural -PathType Leaf)) {
    Write-Host '  NVIDIA''s DLSS 5 model, nvngx_dlssnr.dll, was not found. It is NVIDIA''s file and is not downloaded here:'
    Write-Host '  name yours with -NeuralRuntime <path to nvngx_dlssnr.dll>, or put it in the Streamline folder'
    Write-Host "  ($($streamlineDirs -join '; '))."
    exit 1
}
$neural = (Resolve-Path -LiteralPath $neural).ProviderPath
$check = Test-NvidiaSigned $neural
if (-not $check.Ok) {
    Write-Host "  $neural is not validly signed by NVIDIA Corporation (signature: $($check.Status)$(if ($check.Signer) { ', ' + $check.Signer })): not used."
    exit 1
}
Write-Host "  nvngx_dlssnr.dll: $neural, signed by NVIDIA Corporation"

New-Item -ItemType Directory -Force $dir | Out-Null
foreach ($a in $archives) {
    Write-Host "$($a.Name):"
    $file = Join-Path $downloads $a.File
    Get-Checked $a.Url $file $a.Sha256
    $zip = Open-Zip $file
    try { foreach ($t in $a.Take) { Write-Checked (Read-Entry $zip $t.From) $t.To $t.Sha256 } } finally { $zip.Dispose() }
}
Write-Host 'Shader headers (crosire/reshade-shaders) and licence:'
foreach ($s in $singles) {
    $file = Join-Path $downloads ($s.To -replace '[\\/]', '_')
    Get-Checked $s.Url $file $s.Sha256
    Write-Checked ([IO.File]::ReadAllBytes($file)) $s.To $s.Sha256
}

# NVIDIA's files, from where you keep them: copied, then the copy's digest compared with the original's.
Write-Host 'NVIDIA''s files (yours, not downloaded):'
$nvidia = @(@{ Name = 'nvngx_dlssnr.dll'; From = $neural })
$dlss = $streamlineDirs | ForEach-Object { Join-Path $_ 'nvngx_dlss.dll' } | Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } | Select-Object -First 1
if ($dlss) {
    if ((Test-NvidiaSigned $dlss).Ok) { $nvidia += @{ Name = 'nvngx_dlss.dll'; From = (Resolve-Path -LiteralPath $dlss).ProviderPath } }
    else { Write-Host "  $dlss is not validly signed by NVIDIA Corporation: left out." }
}
foreach ($n in $nvidia) {
    $want = Get-Sha256 $n.From
    $to = Join-Path $dir $n.Name
    if (-not ((Test-Path -LiteralPath $to -PathType Leaf) -and (Get-Sha256 $to) -eq $want)) {
        Copy-Item -LiteralPath $n.From -Destination "$to.part" -Force
        if ((Get-Sha256 "$to.part") -ne $want) { Remove-Item -LiteralPath "$to.part" -Force; throw "The copy of $($n.From) differs from it. Stopped." }
        Move-Item -LiteralPath "$to.part" -Destination $to -Force
    }
    Write-Host "  $($n.Name)  sha256 $want"
}

Write-Host 'Settings (experiment-feeder-templates):'
foreach ($c in $configs) {
    $to = Join-Path $dir $c.To
    if ((Test-Path -LiteralPath $to) -and -not $ResetConfig) { Write-Host "  $($c.To) kept (-ResetConfig replaces it)"; continue }
    $text = [IO.File]::ReadAllText((Join-Path $templates $c.From)) -replace "`r`n", "`n"
    if ($c.Crlf) { $text = $text -replace "`n", "`r`n" }
    [IO.File]::WriteAllText($to, $text, [Text.UTF8Encoding]::new($false))
    Write-Host "  $($c.To)"
}
if (-not $KeepDownloads) { Remove-Item -LiteralPath $downloads -Recurse -Force -ErrorAction SilentlyContinue }
Write-Host ''
Write-Host 'Done. In the game, F1 > RENDER PATH > DLSS5 FEEDER EXPERIMENTAL, then restart; the Home key opens the'
Write-Host 'ReShade/RenoDX overlay with the DLSS 5 options.'
