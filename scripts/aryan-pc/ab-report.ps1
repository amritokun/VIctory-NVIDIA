# Summarises the newest VIctory release logs (Claude, 2026-11-29): .\ab-report.ps1 [-Last 4]
# For each run: settings, median base FPS in play (frames between 5 and 60 fps), median preparing,
# copies, copying back, and how often the card ran out of video memory.
param([int]$Last = 4)
$dir = Join-Path $env:LOCALAPPDATA 'victory\logs'
function Median($xs) { $s = @($xs | Sort-Object); if ($s.Count -eq 0) { return $null }; $s[[int][math]::Floor($s.Count / 2)] }
Get-ChildItem $dir -Filter 'victory-nvidia-play-*.log' | Sort-Object LastWriteTime -Descending | Select-Object -First $Last | Sort-Object LastWriteTime | ForEach-Object {
    $raw = (Get-Content $_.FullName -Raw) -replace '\x1b\[[0-9;]*m', ''
    $lines = $raw -split "\r?\n"
    $head = $lines[0]
    $pick = { param($k) if ($head -match "\b$k=(\S+)") { $matches[1] } else { '-' } }
    $rows = foreach ($l in $lines) {
        if ($l -match '\s([0-9.]+) fps, [0-9.]+ ms/frame \(([0-9.]+) preparing: copies ([0-9.]+) ms ([0-9.]+) MB.*?; ([0-9.]+) copying back') {
            $f = [double]$matches[1]
            if ($f -gt 5 -and $f -lt 60) { [pscustomobject]@{ fps = $f; prep = [double]$matches[2]; copies = [double]$matches[3]; mb = [double]$matches[4]; back = [double]$matches[5] } }
        }
    }
    $vram = ($lines | Select-String 'out of VRAM|past its budget').Count
    $press = ($lines | Select-String 'host memory pressure:').Count
    [pscustomobject]@{
        log      = $_.Name -replace 'victory-nvidia-play-', ''
        console  = (& $pick 'console')
        dlss     = (& $pick 'VICTORY_DLSS_MODE')
        fg       = (& $pick 'VICTORY_FRAMEGEN_X')
        winbar   = (& $pick 'VICTORY_WINDOWS_BAR_MB')
        wcbar    = (& $pick 'VICTORY_WC_BAR')
        samples  = @($rows).Count
        fps      = Median ($rows | ForEach-Object fps)
        prep_ms  = Median ($rows | ForEach-Object prep)
        copy_ms  = Median ($rows | ForEach-Object copies)
        copy_mb  = Median ($rows | ForEach-Object mb)
        back_ms  = Median ($rows | ForEach-Object back)
        vram_warn = $vram
        ram_warn = $press
    }
} | Format-Table -AutoSize | Out-String -Width 220
