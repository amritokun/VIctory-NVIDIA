# Screenshots of the game window every few seconds, named by UTC time, so that
# each one lines up with the layer's log (whose timestamps are UTC). Run it in a
# second PowerShell window before or after starting the game; it waits for the
# game window, captures until the game ends, then says where the shots are.
#
#   powershell -ExecutionPolicy Bypass -File watch-screen.ps1 [-Every 3] [-Scale 0.5]
#
# Shots go to %LOCALAPPDATA%\victory\shots\<start time>\shot-<UTC>.jpg.
# Then: python3 scripts/shots_vs_log.py <log> <shots folder> pairs each shot with
# the log's frame line of the same moment and says how dark the picture is.
param(
    [double]$Every = 3,
    [double]$Scale = 0.5,
    [string]$Process = 'victory*',
    [int]$WaitMinutes = 15
)
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
Add-Type @'
using System;
using System.Runtime.InteropServices;
public static class Win {
    [StructLayout(LayoutKind.Sequential)] public struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] public static extern bool SetProcessDPIAware();
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
    [DllImport("user32.dll")] public static extern bool IsIconic(IntPtr h);
}
'@
[void][Win]::SetProcessDPIAware()

$home_ = if ($env:VICTORY_HOME) { $env:VICTORY_HOME } else { Join-Path $env:LOCALAPPDATA 'victory' }
$dir = Join-Path $home_ ("shots\" + (Get-Date -Format 'yyyyMMdd-HHmmss'))
New-Item -ItemType Directory -Force -Path $dir | Out-Null
$codec = [System.Drawing.Imaging.ImageCodecInfo]::GetImageEncoders() | Where-Object { $_.MimeType -eq 'image/jpeg' }
$params = New-Object System.Drawing.Imaging.EncoderParameters 1
$params.Param[0] = New-Object System.Drawing.Imaging.EncoderParameter ([System.Drawing.Imaging.Encoder]::Quality), 85L

function Find-Window {
    Get-Process -Name $Process -ErrorAction SilentlyContinue |
        Where-Object { $_.MainWindowHandle -ne 0 } |
        Sort-Object StartTime -Descending | Select-Object -First 1
}

Write-Host "Waiting for the game window (process '$Process')..."
$deadline = (Get-Date).AddMinutes($WaitMinutes)
while (-not ($p = Find-Window)) {
    if ((Get-Date) -gt $deadline) { Write-Host 'No game window appeared.'; exit 1 }
    Start-Sleep -Milliseconds 500
}
Write-Host "Capturing every $Every s into $dir (close the game to stop)."
# Memory beside the shots, on a background job every 5 s (the counters take
# a few seconds to read, which would slow the shots): the game process's
# private bytes and working set, the PC's free RAM and commit, and the card's
# dedicated and shared memory the process holds (GPU Process Memory), in MB.
$csv = Join-Path $dir 'memory.csv'
'utc,private_mb,working_set_mb,pc_available_mb,commit_mb,commit_limit_mb,gpu_dedicated_mb,gpu_shared_mb,handles,threads' | Set-Content -Encoding ascii $csv
$memJob = Start-Job -ArgumentList $p.Id, $csv -ScriptBlock {
    param($procId, $csv)
    while ($proc = Get-Process -Id $procId -ErrorAction SilentlyContinue) {
        try {
            $os = Get-CimInstance Win32_OperatingSystem -ErrorAction SilentlyContinue
            $perf = Get-CimInstance Win32_PerfFormattedData_PerfOS_Memory -ErrorAction SilentlyContinue
            $ded = 0; $sh = 0
            try {
                $gpu = Get-Counter -Counter "\GPU Process Memory(pid_$($procId)_*)\Dedicated Usage", "\GPU Process Memory(pid_$($procId)_*)\Shared Usage" -ErrorAction Stop
                foreach ($s in $gpu.CounterSamples) {
                    if ($s.Path -like '*dedicated usage') { $ded += $s.CookedValue } else { $sh += $s.CookedValue }
                }
            } catch {}
            $row = @(
                [DateTime]::UtcNow.ToString('yyyy-MM-ddTHH:mm:ss.fff'),
                [int]($proc.PrivateMemorySize64 / 1MB), [int]($proc.WorkingSet64 / 1MB),
                $(if ($os) { [int]($os.FreePhysicalMemory / 1KB) } else { '' }),
                $(if ($perf) { [int]($perf.CommittedBytes / 1MB) } else { '' }),
                $(if ($perf) { [int]($perf.CommitLimit / 1MB) } else { '' }),
                [int]($ded / 1MB), [int]($sh / 1MB), $proc.HandleCount, $proc.Threads.Count
            ) -join ','
            Add-Content -Encoding ascii $csv $row
        } catch {}
        Start-Sleep -Seconds 5
    }
}
$n = 0
while ($true) {
    $p = Find-Window
    if (-not $p) { break }
    $h = $p.MainWindowHandle
    $r = New-Object Win+RECT
    if (-not [Win]::IsIconic($h) -and [Win]::GetWindowRect($h, [ref]$r)) {
        $w = $r.Right - $r.Left; $ht = $r.Bottom - $r.Top
        if ($w -gt 64 -and $ht -gt 64) {
            $bmp = New-Object System.Drawing.Bitmap $w, $ht
            $g = [System.Drawing.Graphics]::FromImage($bmp)
            try {
                $g.CopyFromScreen($r.Left, $r.Top, 0, 0, (New-Object System.Drawing.Size $w, $ht))
                $sw = [int]($w * $Scale); $sh = [int]($ht * $Scale)
                $small = New-Object System.Drawing.Bitmap $bmp, $sw, $sh
                $name = 'shot-' + [DateTime]::UtcNow.ToString('yyyyMMdd-HHmmss.fff') + '.jpg'
                $small.Save((Join-Path $dir $name), $codec, $params)
                $small.Dispose(); $n++
            } catch {
                Write-Host "capture failed: $_"
            } finally { $g.Dispose(); $bmp.Dispose() }
        }
    }
    Start-Sleep -Milliseconds ([int]($Every * 1000))
}
Stop-Job $memJob -ErrorAction SilentlyContinue; Remove-Job $memJob -Force -ErrorAction SilentlyContinue
Write-Host "Game closed: $n shots in $dir (memory every 5 s in memory.csv)"
