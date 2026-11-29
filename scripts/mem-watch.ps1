# Writes victory.exe's memory every 5 s to a CSV, while it runs, beside the play logs:
#   powershell -ExecutionPolicy Bypass -File scripts\mem-watch.ps1
# Columns, in MB: private (committed, RAM + page file), working set (in RAM now), and the machine's free RAM.
# Waits for victory.exe to start and stops 30 s after the last one ends (the warm-up restart is kept).
$logs = Join-Path $env:LOCALAPPDATA 'victory\logs'
New-Item -Path $logs -ItemType Directory -Force | Out-Null
$out = Join-Path $logs ("victory-mem-{0:yyyyMMdd-HHmmss}.csv" -f (Get-Date))
'time,pid,private_mb,working_set_mb,peak_working_set_mb,page_faults,free_ram_mb' | Set-Content $out -Encoding utf8
Write-Host "memory of victory.exe every 5 s in $out"
$seen = $false; $gone = 0
while ($true) {
    $ps = Get-Process victory -ErrorAction SilentlyContinue
    if ($ps) {
        $seen = $true; $gone = 0
        $free = [int]((Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1KB)
        foreach ($p in $ps) {
            '{0:HH:mm:ss},{1},{2},{3},{4},{5},{6}' -f (Get-Date), $p.Id, [int]($p.PrivateMemorySize64 / 1MB),
                [int]($p.WorkingSet64 / 1MB), [int]($p.PeakWorkingSet64 / 1MB), $p.PageFaultCount, $free | Add-Content $out
        }
    } elseif ($seen -and ++$gone -ge 6) { break }
    Start-Sleep -Seconds 5
}
$rows = Import-Csv $out
if ($rows) {
    $m = $rows | ForEach-Object { [int]$_.private_mb } | Measure-Object -Maximum
    $w = $rows | ForEach-Object { [int]$_.working_set_mb } | Measure-Object -Maximum
    $f = $rows | ForEach-Object { [int]$_.free_ram_mb } | Measure-Object -Minimum
    Write-Host ("private max {0} MB, working set max {1} MB, free RAM min {2} MB" -f $m.Maximum, $w.Maximum, $f.Minimum)
}
