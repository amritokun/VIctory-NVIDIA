# Regression and precedence tests for play-foxhound.ps1 VICTORY_TEXTURE_ROOM_PERCENT (#1578).
# Mutation probes (2026-11-29):
#   (a) Removing the post-FG 86% fallback makes non-FG launches return $null instead of '86'
#       (fails the non-FG tests marked [probe-a]).
#   (b) Moving the 86% fallback BEFORE the FSR block makes FSR FG return '86' instead of '80'
#       because FSR checks `if (-not $settings.VICTORY_TEXTURE_ROOM_PERCENT)`
#       (fails the FSR FG test marked [probe-b]).

$scriptPath = Join-Path (Split-Path $PSScriptRoot -Parent) 'play-foxhound.ps1'
. $scriptPath -Exe 'C:\dummy\game_scarlett_master.exe'

Describe 'Resolve-FoxhoundSettings VICTORY_TEXTURE_ROOM_PERCENT (#1578)' {
    $tempRoot = Join-Path ([IO.Path]::GetTempPath()) ("victory-foxhound-test-" + [guid]::NewGuid().ToString('N'))
    $slDir = Join-Path $tempRoot 'sl'
    $fxDir = Join-Path $tempRoot 'fx'
    New-Item -ItemType Directory -Force -Path $slDir, $fxDir | Out-Null
    Set-Content -Path (Join-Path $slDir 'sl.interposer.dll') -Value ''
    Set-Content -Path (Join-Path $fxDir 'amd_fidelityfx_framegeneration_dx12.dll') -Value ''

    try {
        It '[probe-a] sets 86% of OS-reported DXGI budget on non-FG launch with DLSS off' {
            $s = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss off -StreamlineDir $slDir -FidelityFxDir $fxDir
            $s['VICTORY_TEXTURE_ROOM_PERCENT'] | Should Be '86'
            $s['VICTORY_SLOT_EVICT'] | Should Be '1'
        }

        It '[probe-a] sets 86% on non-FG launch with DLSS on' {
            $s = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss quality -StreamlineDir $slDir -FidelityFxDir $fxDir
            $s['VICTORY_DLSS'] | Should Be '1'
            $s['VICTORY_FRAMEGEN'] | Should BeNullOrEmpty
            $s['VICTORY_TEXTURE_ROOM_PERCENT'] | Should Be '86'
        }

        It 'keeps 80% for DLSS 2x Frame Generation' {
            $s = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss quality -FrameGen -FrameGenX 2 -StreamlineDir $slDir -FidelityFxDir $fxDir
            $s['VICTORY_FRAMEGEN'] | Should Be '1'
            $s['VICTORY_TEXTURE_ROOM_PERCENT'] | Should Be '80'
        }

        It 'keeps 74% for DLSS >2x (4x) Frame Generation' {
            $s = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss quality -FrameGen -FrameGenX 4 -StreamlineDir $slDir -FidelityFxDir $fxDir
            $s['VICTORY_FRAMEGEN'] | Should Be '1'
            $s['VICTORY_TEXTURE_ROOM_PERCENT'] | Should Be '74'
        }

        It 'keeps 86% for FG-ready-off' {
            $s = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss quality -FrameGenReady -StreamlineDir $slDir -FidelityFxDir $fxDir
            $s['VICTORY_FRAMEGEN'] | Should Be '1'
            $s['VICTORY_FRAMEGEN_X'] | Should Be '0'
            $s['VICTORY_TEXTURE_ROOM_PERCENT'] | Should Be '86'
        }

        It '[probe-b] keeps 80% for AMD FSR 3 Frame Generation (not clobbered by 86% fallback)' {
            $s = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss off -FgType fsr -FrameGen -StreamlineDir $slDir -FidelityFxDir $fxDir
            $s['VICTORY_FSR_FRAMEGEN'] | Should Be '1'
            $s['VICTORY_TEXTURE_ROOM_PERCENT'] | Should Be '80'
        }

        It 'lets saved victory-settings.txt ($Menu) override the 86% fallback' {
            $menu = [ordered]@{ VICTORY_TEXTURE_ROOM_PERCENT = '75' }
            $s = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss off -Menu $menu -StreamlineDir $slDir -FidelityFxDir $fxDir
            $s['VICTORY_TEXTURE_ROOM_PERCENT'] | Should Be '75'
        }

        It 'lets empty saved value in $Menu unset VICTORY_TEXTURE_ROOM_PERCENT' {
            $menu = [ordered]@{ VICTORY_TEXTURE_ROOM_PERCENT = '' }
            $s = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss off -Menu $menu -StreamlineDir $slDir -FidelityFxDir $fxDir
            $s.ContainsKey('VICTORY_TEXTURE_ROOM_PERCENT') | Should Be $false
        }

        It 'gives -More highest precedence over both $Menu and FG defaults' {
            $menu = [ordered]@{ VICTORY_TEXTURE_ROOM_PERCENT = '75' }
            $s = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss quality -FrameGen -FrameGenX 4 -Menu $menu -More @{ VICTORY_TEXTURE_ROOM_PERCENT = '70' } -StreamlineDir $slDir -FidelityFxDir $fxDir
            $s['VICTORY_TEXTURE_ROOM_PERCENT'] | Should Be '70'
        }
    }
    finally {
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tempRoot
    }
}
