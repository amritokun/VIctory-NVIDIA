param([string]$Id, [string]$Value = '')
. (Join-Path $PSScriptRoot 'victory-i18n.ps1')
if ($Id -eq 'framegen-menu') {
    Write-Host '================================================'
    Write-Host (Get-VictoryMessage framegen-menu-title)
    Write-Host (Get-VictoryMessage framegen-menu-rtx50)
    Write-Host '================================================'
    foreach ($mode in 1..6) { Write-Host "  $mode. $(Get-VictoryMessage "framegen-mode-$mode")" }
    Write-Host (Get-VictoryMessage framegen-menu-quit)
    Write-Host ''
    Write-Host (Get-VictoryMessage framegen-menu-choice) -NoNewline
} else {
    Write-Host (Get-VictoryMessage $Id @{ path = $Value })
}
