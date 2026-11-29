# Windows PowerShell 5.1 reads this file as ASCII. The catalog is explicitly UTF-8.
if (-not $script:VictoryCatalog) {
    $path = Join-Path $PSScriptRoot 'i18n\messages.json'
    $script:VictoryCatalog = Get-Content -LiteralPath $path -Raw -Encoding UTF8 | ConvertFrom-Json
}

function Resolve-VictoryLanguage([string]$SettingsFile, [switch]$IgnoreSaved) {
    $choice = $env:VICTORY_MENU_LANGUAGE
    if (-not $choice -and -not $IgnoreSaved) {
        if (-not $SettingsFile) {
            $SettingsFile = $env:VICTORY_MENU_FILE
            if (-not $SettingsFile) {
                $homeDir = if ($env:VICTORY_HOME) { $env:VICTORY_HOME } elseif ($env:LOCALAPPDATA) { Join-Path $env:LOCALAPPDATA 'victory' }
                if ($homeDir) { $SettingsFile = Join-Path $homeDir 'victory-settings.txt' }
            }
        }
        if ($SettingsFile -and (Test-Path -LiteralPath $SettingsFile -PathType Leaf)) {
            foreach ($line in (Get-Content -LiteralPath $SettingsFile -Encoding UTF8)) {
                if ($line -cmatch '^\s*VICTORY_MENU_LANGUAGE\s*=\s*(.*?)\s*$') { $choice = $Matches[1] }
            }
        }
    }
    if (-not $choice -or $choice.Trim() -eq 'auto') { $choice = [Globalization.CultureInfo]::CurrentUICulture.Name }
    $tag = $choice.Trim().Replace('_', '-')
    if ($tag -match '^(zh-SG|zh-Hans)(-|$)') { $tag = 'zh-CN' }
    while ($tag) {
        if ($script:VictoryCatalog.PSObject.Properties[$tag]) { return $tag }
        $end = $tag.LastIndexOf('-')
        if ($end -lt 0) { break }
        $tag = $tag.Substring(0, $end)
    }
    return 'en'
}

$script:VictoryLanguage = Resolve-VictoryLanguage
function Get-VictoryMessage([string]$Id, [hashtable]$Values = @{}) {
    $template = $script:VictoryCatalog.$($script:VictoryLanguage).$Id
    if (-not $template) { $template = $script:VictoryCatalog.en.$Id }
    if (-not $template) { return "[$Id]" }
    [regex]::Replace($template, '\{([\w-]+)\}', { param($m) [string]$Values[$m.Groups[1].Value] })
}
