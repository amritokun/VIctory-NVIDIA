# Two-routes-one-answer parity guard between `apps/victory/src/play.rs` (`const SETTINGS`)
# and `scripts/play-foxhound.ps1` (`Resolve-FoxhoundSettings`) (#2323, #1922).
#
# Mutation probes (2026-11-29):
#   (a) Changing `VICTORY_NAN_SCRUB` or `VICTORY_TEXTURE_STAGE_MS` in `play-foxhound.ps1`
#       away from `play.rs` fails the derived `SETTINGS` parity test [probe-a].
#   (b) Re-enabling `VICTORY_AMBIENT_SPECULAR = '1'` by default in `play-foxhound.ps1`
#       fails the broken-reflections guard [probe-b].

$repoRoot = Split-Path (Split-Path $PSScriptRoot -Parent) -Parent
$scriptPath = Join-Path $repoRoot 'scripts\play-foxhound.ps1'
$playRsPath = Join-Path $repoRoot 'apps\victory\src\play.rs'
. $scriptPath -Exe 'C:\dummy\game_scarlett_master.exe'

function Get-PlayRsSettings {
    param([Parameter(Mandatory)][string]$Path)
    $raw = [IO.File]::ReadAllText($Path)
    $m = [regex]::Match($raw, '(?ms)const SETTINGS:\s*&\[\(&str,\s*&str\)\]\s*=\s*&\[(.*?)\];')
    if (-not $m.Success) {
        throw "Could not parse const SETTINGS block from $Path (refusing to fail open)."
    }
    $out = [ordered]@{}
    foreach ($line in ($m.Groups[1].Value -split "`r?`n")) {
        $trimmed = $line.Trim()
        if (-not $trimmed -or $trimmed.StartsWith('//')) { continue }
        $entry = [regex]::Match($trimmed, '^\("([A-Z0-9_]+)",\s*"([^"]*)"\),?$')
        if (-not $entry.Success) {
            throw "Unparseable entry in play.rs SETTINGS: '$trimmed' (refusing to skip)."
        }
        $out[$entry.Groups[1].Value] = $entry.Groups[2].Value
    }
    if ($out.Count -lt 30) {
        throw "Parsed suspiciously few entries ($($out.Count)) from play.rs SETTINGS."
    }
    return $out
}

# Explicit, documented waivers where `play-foxhound.ps1` intentionally differs from `play.rs`.
$documentedWaivers = @{
    # Left off in play-foxhound.ps1: measured same speed on RTX 5070 Ti with worse frame pacing
    # and missing character skin on RTX 5070 Laptop (fxceless/victory-fork #89).
    VICTORY_RELAY = 'intentionally unset in play-foxhound.ps1'
}

Describe 'Launcher parity: play-foxhound.ps1 vs apps/victory/src/play.rs (#2323, #1922)' {
    $playRs = Get-PlayRsSettings -Path $playRsPath
    $tempRoot = Join-Path ([IO.Path]::GetTempPath()) ("victory-parity-test-" + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $tempRoot | Out-Null

    try {
        It '[probe-a] matches every non-waived default switch in play.rs SETTINGS' {
            $ps = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss off -PhysicalRamBytes ([uint64]32GB)
            $mismatches = @()
            foreach ($k in $playRs.Keys) {
                if ($documentedWaivers.ContainsKey($k)) { continue }
                $expected = $playRs[$k]
                $actual = if ($ps.ContainsKey($k)) { $ps[$k] } else { '<unset>' }
                if ($actual -ne $expected) {
                    $mismatches += "${k}: play.rs='$expected' vs play-foxhound.ps1='$actual'"
                }
            }
            ($mismatches -join '; ') | Should Be ''
        }

        It '[probe-b] leaves VICTORY_AMBIENT_SPECULAR unset by default (matching play.rs)' {
            $playRs.Contains('VICTORY_AMBIENT_SPECULAR') | Should Be $false
            $ps = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss off -PhysicalRamBytes ([uint64]32GB)
            $ps.ContainsKey('VICTORY_AMBIENT_SPECULAR') | Should Be $false
        }

        It 'preserves user override precedence (-More > $Menu > base defaults) for reconciled switches' {
            $menu = [ordered]@{
                VICTORY_AMBIENT_SPECULAR = '1'
                VICTORY_TEXTURE_STAGE_MS = '32'
            }
            $ps = Resolve-FoxhoundSettings -Repo $tempRoot -Dlss off -Menu $menu -More @{
                VICTORY_TEXTURE_STAGE_MS = '16'
                VICTORY_NAN_SCRUB        = '0'
            } -PhysicalRamBytes ([uint64]32GB)
            $ps['VICTORY_AMBIENT_SPECULAR'] | Should Be '1'
            $ps['VICTORY_TEXTURE_STAGE_MS'] | Should Be '16'
            $ps['VICTORY_NAN_SCRUB'] | Should Be '0'
        }
    }
    finally {
        Remove-Item -Recurse -Force -ErrorAction SilentlyContinue $tempRoot
    }
}
