# Puts the files of the dump read most often onto the SSD and leaves links in their place, for a PC whose dump sits on
# a hard disk (measured 28 Nov 2026 with VICTORY_DSTORAGE_LOG: the hard disk did ~170 reads a second, every read waited
# 3 to 10 s on average). The originals stay on the hard disk renamed *.sur-hdd, so -Undo puts everything back.
#   ssd-hot-files.ps1                 move (run as administrator: links to files need it)
#   ssd-hot-files.ps1 -Undo           links removed, originals renamed back
#   ssd-hot-files.ps1 -Items 'levels.rpf,data\ttdb\maps'   other files or folders (20 GB are left free on the SSD)
param(
    [string]$Game = 'D:\Games\GTA5',
    [string]$Ssd = 'C:\VIctorySSD\GTA5',
    [string[]]$Items = @('shaders.rpf', 'packs.rpf', 'anim.rpf', 'data\ttdb\props'),
    [switch]$Undo,
    [string]$Log = (Join-Path $env:TEMP 'ssd-hot-files.log')
)
$ErrorActionPreference = 'Stop'
# -File passes a list as one text: 'a,b' is split here.
$Items = @($Items | ForEach-Object { $_ -split ',' } | Where-Object { $_ })
$out = New-Object System.Collections.Generic.List[string]
function Say($m) { $out.Add($m); Write-Host $m }
try {
    foreach ($rel in $Items) {
        $src = Join-Path $Game $rel; $dst = Join-Path $Ssd $rel; $keep = "$src.sur-hdd"
        $item = Get-Item -LiteralPath $src -Force -ErrorAction SilentlyContinue
        if ($Undo) {
            if ($item -and $item.LinkType) { Remove-Item -LiteralPath $src -Force -Recurse:$false; Say "link removed: $rel" }
            if (Test-Path -LiteralPath $keep) { Rename-Item -LiteralPath $keep -NewName (Split-Path $src -Leaf); Say "original restored: $rel" }
            continue
        }
        if ($item -and $item.LinkType) { Say "already on SSD: $rel"; continue }
        if (-not $item) { Say "missing, skipped: $rel"; continue }
        $isDir = $item.PSIsContainer
        $size = if ($isDir) { (Get-ChildItem -LiteralPath $src -Recurse -File | Measure-Object Length -Sum).Sum } else { $item.Length }
        $free = (Get-PSDrive ($Ssd.Substring(0, 1))).Free
        if ($size + 20GB -gt $free) { Say ("not enough space for {0} ({1:N1} GB, {2:N1} GB free): stopped" -f $rel, ($size / 1GB), ($free / 1GB)); break }
        New-Item -ItemType Directory -Force -Path (Split-Path $dst -Parent) | Out-Null
        if ($isDir) { robocopy $src $dst /E /COPY:DAT /R:2 /W:2 /NP /NFL /NDL /NJH /NJS | Out-Null }
        else { robocopy (Split-Path $src -Parent) (Split-Path $dst -Parent) (Split-Path $src -Leaf) /COPY:DAT /R:2 /W:2 /NP /NFL /NDL /NJH /NJS | Out-Null }
        $copied = if ($isDir) { (Get-ChildItem -LiteralPath $dst -Recurse -File | Measure-Object Length -Sum).Sum } else { (Get-Item -LiteralPath $dst).Length }
        if ($copied -ne $size) { Say "incomplete copy of $rel ($copied of $size bytes): original left in place"; continue }
        Rename-Item -LiteralPath $src -NewName ((Split-Path $src -Leaf) + '.sur-hdd')
        if ($isDir) { New-Item -ItemType Junction -Path $src -Target $dst | Out-Null }
        else { New-Item -ItemType SymbolicLink -Path $src -Target $dst | Out-Null }
        Say ("moved to SSD: {0} ({1:N1} GB)" -f $rel, ($size / 1GB))
    }
    Say ("C: free: {0:N1} GB" -f ((Get-PSDrive C).Free / 1GB))
} catch { Say "ERROR: $($_.Exception.Message)" }
$out | Set-Content -LiteralPath $Log -Encoding UTF8
