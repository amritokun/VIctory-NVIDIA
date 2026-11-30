# Machine output from victory.exe. Old builds have English output only.
function Get-VictoryConfig([string]$Victory, [string]$Directory) {
    $ErrorActionPreference = 'Continue'
    $encoding = [Console]::OutputEncoding
    Push-Location -LiteralPath $Directory
    try {
        [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
        $lines = @(& $Victory config --json 2>&1)
        $code = $LASTEXITCODE
        foreach ($line in $lines) {
            if ($line -is [string] -and $line.StartsWith('{')) {
                $config = $line | ConvertFrom-Json -ErrorAction Stop
                if ($config.version -eq 1 -and $config.PSObject.Properties['policy_violations']) {
                    if ($code -ne 0 -or $config.policy_violations.Count) { throw ($lines -join "`n") }
                    return $config
                }
            }
        }
        if (($lines -join "`n") -notmatch "unexpected argument '--json'") { throw ($lines -join "`n") }
        $lines = @(& $Victory config 2>&1)
        if ($LASTEXITCODE -ne 0 -or ($lines -match '^POLICY VIOLATION:')) { throw ($lines -join "`n") }
        $config = @{ game_dir = $null; cache_dir = $null; data_dir = $null }
        foreach ($line in $lines) {
            if ($line -match '^(game_dir|cache_dir|data_dir)\s*:\s*(.+?)(\s+\(does not exist\))?$' -and $Matches[2] -ne '(not set)') {
                $config[$Matches[1]] = $Matches[2]
            }
        }
        return [pscustomobject]$config
    } finally {
        Pop-Location
        [Console]::OutputEncoding = $encoding
    }
}

function Read-VictoryStatus([string]$Path, [ref]$Offset) {
    if (-not $Path -or -not (Test-Path -LiteralPath $Path -PathType Leaf)) { return }
    $encoding = [Text.UTF8Encoding]::new($false)
    try {
        $file = [IO.File]::Open($Path, 'Open', 'Read', 'ReadWrite')
        try {
            if ($file.Length -lt $Offset.Value) { $Offset.Value = 0L }
            if ($file.Length -eq $Offset.Value) { return }
            $file.Position = $Offset.Value
            $reader = [IO.StreamReader]::new($file, $encoding)
            $text = $reader.ReadToEnd()
            $reader.Dispose()
        } finally { $file.Dispose() }
    } catch [IO.IOException] { return }
    # A writer may still be appending the last line, so retry it on the next read.
    $end = $text.LastIndexOf("`n")
    if ($end -lt 0) { return }
    $text = $text.Substring(0, $end + 1)
    $Offset.Value += $encoding.GetByteCount($text)
    foreach ($line in $text -split "`n") {
        if (-not $line) { continue }
        try {
            $record = $line | ConvertFrom-Json -ErrorAction Stop
            if ($record.version -eq 1 -and $record.event) { $record }
        } catch { }
    }
}
