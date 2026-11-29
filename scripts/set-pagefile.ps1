# Sets Windows' page file for this program's memory needs, or puts Windows' own setting back. The title reserves
# about 33 GB ("commit"); with Windows' automatic page file (often 4-8 GB) and other programs open, the PC's commit
# limit (RAM + page file) can run out. The driver then refuses to make pipelines (E_OUTOFMEMORY: the F3 panel's
# "DRAWS SKIPPED"), the memory guard puts compiles off, and the game stalls at a few frames a second. Measured on
# an RTX 3090 with 48 GB RAM (#2973): a 6.6 GB automatic page file left 0.3 GB of commit, 100+ refusals and 3.5 fps;
# a fixed 64 GB page file, 0 refusals and 18-20 fps rendered.
#
# Run it from an administrator PowerShell, then restart the PC:
#   powershell -ExecutionPolicy Bypass -File scripts\set-pagefile.ps1            a fixed 64 GB page file on C:
#   powershell -ExecutionPolicy Bypass -File scripts\set-pagefile.ps1 -Default   Windows' automatic page file again
#   powershell -ExecutionPolicy Bypass -File scripts\set-pagefile.ps1 -Show      what is set now (changes nothing)
# -SizeGB and -Drive pick another size or drive. Nothing is changed when the drive lacks the room (the size plus
# 8 GB free).
param(
    [switch]$Default,
    [switch]$Show,
    [ValidateRange(16, 256)][int]$SizeGB = 64,
    [ValidatePattern('^[A-Za-z]$')][string]$Drive = 'C'
)
$ErrorActionPreference = 'Stop'

function Show-PageFile {
    $cs = Get-CimInstance Win32_ComputerSystem
    $os = Get-CimInstance Win32_OperatingSystem
    "Automatic page file: $($cs.AutomaticManagedPagefile)"
    Get-CimInstance Win32_PageFileSetting | ForEach-Object { "Set: $($_.Name), $($_.InitialSize)-$($_.MaximumSize) MB" }
    Get-CimInstance Win32_PageFileUsage | ForEach-Object { "In use now: $($_.Name), $($_.AllocatedBaseSize) MB" }
    'Commit limit now: {0:N1} GB, free {1:N1} GB' -f ($os.TotalVirtualMemorySize / 1MB), ($os.FreeVirtualMemory / 1MB)
}

if ($Show) { Show-PageFile; return }

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw 'Run this from an administrator PowerShell (right-click PowerShell, Run as administrator).' }

$cs = Get-CimInstance Win32_ComputerSystem
if ($Default) {
    Get-CimInstance Win32_PageFileSetting | Remove-CimInstance
    Set-CimInstance -InputObject $cs -Property @{ AutomaticManagedPagefile = $true }
    "Windows manages the page file again. Restart the PC for it to take effect."
    return
}

$mb = [uint32]($SizeGB * 1024)
$free = (Get-PSDrive $Drive).Free
if ($free -lt ($SizeGB + 8) * 1GB) {
    throw ('{0}: has {1:N0} GB free; a {2} GB page file needs {3} GB. Nothing was changed.' -f $Drive, ($free / 1GB), $SizeGB, ($SizeGB + 8))
}
if ($cs.AutomaticManagedPagefile) { Set-CimInstance -InputObject $cs -Property @{ AutomaticManagedPagefile = $false } }
$name = "$($Drive.ToUpper()):\pagefile.sys"
$pf = Get-CimInstance Win32_PageFileSetting | Where-Object { $_.Name -ieq $name }
if ($pf) { Set-CimInstance -InputObject $pf -Property @{ InitialSize = $mb; MaximumSize = $mb } }
else { New-CimInstance -ClassName Win32_PageFileSetting -Property @{ Name = $name; InitialSize = $mb; MaximumSize = $mb } | Out-Null }
"Page file on $($Drive.ToUpper()): set to a fixed $SizeGB GB. Restart the PC for it to take effect."
"To undo: powershell -ExecutionPolicy Bypass -File scripts\set-pagefile.ps1 -Default"
