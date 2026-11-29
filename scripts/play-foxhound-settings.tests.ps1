$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$temp = Join-Path ([System.IO.Path]::GetTempPath()) ('victory-menu-settings-' + [guid]::NewGuid().ToString('N'))
$scripts = Join-Path $temp 'scripts'
New-Item -ItemType Directory -Path $scripts | Out-Null

try {
    $launcher = Join-Path $scripts 'play-foxhound.ps1'
    Copy-Item -LiteralPath (Join-Path $repo 'scripts/play-foxhound.ps1') -Destination $launcher
    $menuFile = Join-Path $temp 'victory-settings.txt'

    $readSettings = {
        param([string]$Language)
        Set-Content -LiteralPath $menuFile -Value @(
            "VICTORY_MENU_LANGUAGE=$Language",
            'VICTORY_MENU_FPS=60'
        )
        $output = & (Join-Path $PSHOME 'powershell.exe') -NoProfile -File $launcher -Exe 'D:\dummy\game_scarlett_master.exe' -Dlss off -SettingsOnly
        if ($LASTEXITCODE -ne 0) { throw "play-foxhound.ps1 -SettingsOnly exited with $LASTEXITCODE" }
        return ($output -join "`n" | ConvertFrom-Json)
    }

    $settings = & $readSettings 'en'
    if ($settings.VICTORY_MENU_LANGUAGE -cne 'en') { throw "language was not forwarded: $($settings.VICTORY_MENU_LANGUAGE)" }
    if ($settings.VICTORY_MENU_FPS -cne '60') { throw "FPS was not forwarded: $($settings.VICTORY_MENU_FPS)" }
    if ($settings.VICTORY_FRAME_INTERVAL_MS -cne '16.667') { throw "FPS did not reach the launch clock: $($settings.VICTORY_FRAME_INTERVAL_MS)" }

    foreach ($language in @('', 'EN', 'fr')) {
        $settings = & $readSettings $language
        if ($settings.VICTORY_MENU_LANGUAGE -cne 'auto') { throw "invalid language '$language' did not fall back to auto" }
        if ($settings.VICTORY_MENU_FPS -cne '60') { throw "FPS was lost while validating language '$language'" }
    }

    Write-Output 'PowerShell menu settings round-trip passed'
}
finally {
    Remove-Item -LiteralPath $temp -Recurse -Force -ErrorAction SilentlyContinue
}
