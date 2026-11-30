# SPDX-License-Identifier: GPL-3.0-or-later
[CmdletBinding()]
param([string]$Repo = (Split-Path $PSScriptRoot -Parent))
. (Join-Path $PSScriptRoot 'victory-i18n.ps1')
$ErrorActionPreference = 'Stop'
$sha = '64d4931b3dd90305134512b805fc98f04119fb6e'
$dest = Join-Path ([IO.Path]::GetTempPath()) ('victory-baseline-' + [guid]::NewGuid().ToString('N'))
& git -C $Repo worktree add --detach $dest $sha
if ($LASTEXITCODE -ne 0) { throw (Get-VictoryMessage lowspec-worktree-error) }
Push-Location $dest
try {
    foreach ($argsList in @(
        @{Args=@('fmt','--all','--','--check')},
        @{Args=@('clippy','--workspace','--all-targets','--locked','--','-D','warnings')},
        @{Args=@('test','--workspace','--locked')},
        @{Args=@('build','--release','--locked','-p','victory')}
    )) {
        $a = $argsList.Args
        & cargo @a
        if ($LASTEXITCODE -ne 0) { throw (Get-VictoryMessage lowspec-cargo-error @{command = $a; code = $LASTEXITCODE}) }
    }
    Write-Host (Get-VictoryMessage lowspec-built @{path = $dest})
} finally { Pop-Location; Write-Host (Get-VictoryMessage lowspec-retained @{path = $dest}) }
