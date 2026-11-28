#requires -Version 5.1
<#
  Launcher gráfico do primeiro teste de gameplay.
  A abertura deste arquivo nunca inicia o jogo; isso só ocorre no botão
  "Iniciar perfil". Os eventos usam um estado explícito e GetNewClosure(),
  porque callbacks do Windows PowerShell 5.1 não devem depender do escopo
  local de uma função que já terminou.
#>
[CmdletBinding()]
param(
    # Internal validation mode used by maintainers; it never starts the game.
    [switch]$SelfTest,
    [switch]$SelfTestGpu,
    [switch]$SelfTestStreams,
    [ValidateRange(5, 300)]
    [int]$GpuDiagnosticTimeoutSeconds = 30
)

$ErrorActionPreference = 'Stop'
$repo = Split-Path -Parent $PSScriptRoot
$preferredTestRoot = Join-Path $env:LOCALAPPDATA 'Victory-GameplayTest-20261128'
$expectedExperimentalSha256 = 'E59EDA404A9095A1EEAE47D339F6549D75D99207FFAA27B716353926B070A4ED'

Add-Type -AssemblyName System.Windows.Forms
Add-Type -AssemblyName System.Drawing
Import-Module Microsoft.PowerShell.Utility -Global -ErrorAction SilentlyContinue | Out-Null
[System.Windows.Forms.Application]::EnableVisualStyles()

function New-Point([int]$x, [int]$y) {
    return [System.Drawing.Point]::new([int]$x, [int]$y)
}

function New-Size([int]$width, [int]$height) {
    return [System.Drawing.Size]::new([int]$width, [int]$height)
}

function New-Label([string]$text, [int]$x, [int]$y, [int]$width = 180, [int]$height = 25) {
    $label = New-Object System.Windows.Forms.Label
    $label.Text = $text
    $label.Location = New-Point $x $y
    $label.Size = New-Size $width $height
    $label.AutoSize = $false
    return $label
}

function New-TextBox([int]$x, [int]$y, [int]$width = 650) {
    $box = New-Object System.Windows.Forms.TextBox
    $box.Location = New-Point $x $y
    $box.Size = New-Size $width 25
    $box.Anchor = [System.Windows.Forms.AnchorStyles]::Top -bor [System.Windows.Forms.AnchorStyles]::Left -bor [System.Windows.Forms.AnchorStyles]::Right
    return $box
}

function Write-Status([hashtable]$state, [string]$line) {
    $state.Status.AppendText([string]$line + [Environment]::NewLine)
    $state.Status.ScrollToCaret()
}

function Show-Error([hashtable]$state, [string]$title, [object]$errorRecord) {
    $exception = $errorRecord.Exception
    if ($exception.InnerException) {
        $details = '{0}: {1}`r`nInner: {2}: {3}' -f $exception.GetType().FullName, $exception.Message, $exception.InnerException.GetType().FullName, $exception.InnerException.Message
    } else {
        $details = '{0}: {1}' -f $exception.GetType().FullName, $exception.Message
    }
    Write-Status $state (('[ERRO] {0}{1}{2}' -f $title, [Environment]::NewLine, $details))
    $state.LastError = $details
    if (-not $state.SelfTestMode) {
        [System.Windows.Forms.MessageBox]::Show($details, $title, [System.Windows.Forms.MessageBoxButtons]::OK, [System.Windows.Forms.MessageBoxIcon]::Error) | Out-Null
    }
}

function Get-Sha256([string]$path) {
    if (-not (Test-Path -LiteralPath $path -PathType Leaf)) { return '<ausente>' }
    $hashCommand = Get-Command -Name Get-FileHash -Module Microsoft.PowerShell.Utility -ErrorAction SilentlyContinue
    if ($hashCommand) {
        try {
            return (& $hashCommand -LiteralPath $path -Algorithm SHA256 -ErrorAction Stop).Hash.ToUpperInvariant()
        } catch {
            # Fall through to the framework implementation below. The
            # callback may run in a PowerShell 5.1 scope without the module's
            # command table even after the explicit import above.
        }
    }
    $stream = $null
    $algorithm = $null
    try {
        $stream = [System.IO.File]::OpenRead($path)
        $algorithm = [System.Security.Cryptography.SHA256]::Create()
        $bytes = $algorithm.ComputeHash($stream)
        return ([System.BitConverter]::ToString($bytes)).Replace('-', '').ToUpperInvariant()
    } finally {
        if ($algorithm) { $algorithm.Dispose() }
        if ($stream) { $stream.Dispose() }
    }
}

function Quote-Argument([string]$value) {
    return '"' + ($value -replace '(\\*)"', '$1$1\"' -replace '(\\+)$', '$1$1') + '"'
}

function Get-StreamlineInfo([string]$root, [bool]$includeHashes = $false) {
    # Do not download or copy SDK files. The explicit SDK location is the
    # authorized installation supplied for this test; the other candidates
    # keep the launcher portable for an isolated checkout.
    $candidates = New-Object System.Collections.Generic.List[string]
    foreach ($candidate in @(
        $env:VICTORY_STREAMLINE_DIR,
        (Join-Path $root 'nvidia-sdk\Streamline\bin\x64'),
        (Join-Path $root 'nvidia-sdk\bin\x64'),
        (Join-Path $env:USERPROFILE 'Downloads\Victory-NVIDIA-Teste\NVIDIA-SDK\bin\x64'),
        'C:\Users\rilld\Downloads\Victory-NVIDIA-Teste\NVIDIA-SDK\bin\x64',
        (Join-Path $env:LOCALAPPDATA 'victory\nvidia-sdk\Streamline\bin\x64'),
        (Join-Path $env:LOCALAPPDATA 'victory\nvidia-sdk\bin\x64')
    )) {
        if (-not [string]::IsNullOrWhiteSpace([string]$candidate) -and -not $candidates.Contains([string]$candidate)) {
            [void]$candidates.Add([string]$candidate)
        }
    }
    $required = @('sl.interposer.dll', 'sl.common.dll', 'sl.dlss.dll', 'nvngx_dlss.dll')
    $optional = @('sl.reflex.dll', 'sl.pcl.dll', 'sl.nvperf.dll', 'nvngx_dlssg.dll')
    $firstExisting = $null
    foreach ($candidate in $candidates) {
        if (-not (Test-Path -LiteralPath $candidate -PathType Container)) { continue }
        if (-not $firstExisting) { $firstExisting = $candidate }
        $missing = @($required | Where-Object { -not (Test-Path -LiteralPath (Join-Path $candidate $_) -PathType Leaf) })
        if ($missing.Count -ne 0) { continue }
        $files = @()
        foreach ($name in ($required + $optional)) {
            $file = Join-Path $candidate $name
            if (Test-Path -LiteralPath $file -PathType Leaf) {
                $item = Get-Item -LiteralPath $file
                $files += [pscustomobject]@{
                    Name = $name
                    Path = $item.FullName
                    Length = [int64]$item.Length
                    Sha256 = if ($includeHashes) { Get-Sha256 $item.FullName } else { '<não calculado>' }
                    Optional = ($optional -contains $name)
                }
            }
        }
        return [pscustomobject]@{
            Valid = $true
            Path = $candidate
            Required = $required
            Optional = $optional
            Missing = @()
            Files = $files
        }
    }
    $missing = $required
    if ($firstExisting) {
        $missing = @($required | Where-Object { -not (Test-Path -LiteralPath (Join-Path $firstExisting $_) -PathType Leaf) })
    }
    return [pscustomobject]@{
        Valid = $false
        Path = $firstExisting
        Required = $required
        Optional = $optional
        Missing = $missing
        Files = @()
    }
}

function Find-Streamline([string]$root) {
    $info = Get-StreamlineInfo $root
    if ($info.Valid) { return $info.Path }
    return $null
}

function New-IsolatedConfig([string]$profileDir, [string]$cacheDir, [string]$dataDir) {
    $configPath = Join-Path $profileDir 'victory.toml'
    $cacheValue = $cacheDir.Replace('\', '/').Replace("'", "''")
    $dataValue = $dataDir.Replace('\', '/').Replace("'", "''")
    @(
        '# Configuração isolada gerada pelo launcher; não altera arquivos do jogo.'
        '[paths]'
        "cache_dir = '$cacheValue'"
        "data_dir = '$dataValue'"
    ) | Set-Content -LiteralPath $configPath -Encoding UTF8
    return $configPath
}

function New-IsolatedMenu([string]$homeDir) {
    $menuPath = Join-Path $homeDir 'victory-settings.txt'
    @(
        '# Menu isolado do launcher; dependências opcionais e Frame Generation ficam desligados.'
        'VICTORY_MENU_DLSS=performance'
        'VICTORY_MENU_FRAMEGEN=0'
        'VICTORY_MENU_FG_TYPE=dlss'
        'VICTORY_MENU_FPS=30'
        'VICTORY_MFG_UNLOCKER=0'
    ) | Set-Content -LiteralPath $menuPath -Encoding UTF8
    return $menuPath
}

function Get-TestRoot {
    $candidates = @(
        $preferredTestRoot,
        (Join-Path ([System.IO.Path]::GetTempPath()) 'Victory-GameplayTest-20261128')
    )
    foreach ($candidate in $candidates) {
        $probe = $null
        try {
            if (-not (Test-Path -LiteralPath $candidate -PathType Container)) {
                New-Item -ItemType Directory -Force -Path $candidate | Out-Null
            }
            $probe = Join-Path $candidate ('.launcher-write-test-' + [guid]::NewGuid().ToString('N'))
            New-Item -ItemType File -Path $probe -Force -ErrorAction Stop | Out-Null
            Remove-Item -LiteralPath $probe -Force -ErrorAction Stop
            return $candidate
        } catch {
            # Continue to the isolated temporary location if the preferred
            # per-user location is restricted by policy or the environment.
            if ($probe -and (Test-Path -LiteralPath $probe -PathType Leaf)) {
                Remove-Item -LiteralPath $probe -Force -ErrorAction SilentlyContinue
            }
        }
    }
    throw 'Não foi possível criar uma raiz isolada para o teste em LOCALAPPDATA ou TEMP.'
}

function Add-FilePicker([hashtable]$state, [string]$key, [string]$title) {
    $box = $state[$key]
    $button = New-Object System.Windows.Forms.Button
    $button.Text = 'Selecionar...'
    $button.Location = New-Point 820 ([int]$box.Top - 1)
    $button.Size = New-Size 105 26
    $button.Anchor = [System.Windows.Forms.AnchorStyles]::Top -bor [System.Windows.Forms.AnchorStyles]::Right
    $state.Form.Controls.Add($button)

    $handler = {
        $dialog = New-Object System.Windows.Forms.OpenFileDialog
        try {
            $dialog.Title = $title
            $dialog.Filter = 'Executável (*.exe)|*.exe|Todos os arquivos (*.*)|*.*'
            $dialog.CheckFileExists = $true
            $dialog.Multiselect = $false
            if ($dialog.ShowDialog($state.Form) -eq [System.Windows.Forms.DialogResult]::OK) {
                $target = $state[$key]
                $target.Text = [string]$dialog.FileName
                Write-Status $state ("Arquivo selecionado para {0}: {1}" -f $key, $target.Text)
            }
        } catch {
            Show-Error $state 'Falha ao selecionar arquivo' $_
        } finally {
            $dialog.Dispose()
        }
    }.GetNewClosure()
    $button.Add_Click($handler)
    return $button
}

function Get-InputSnapshot([hashtable]$state) {
    $items = @(
        @('jogo', [string]$state.Game.Text),
        @('original', [string]$state.Original.Text),
        @('experimental', [string]$state.Experimental.Text)
    )
    $errors = New-Object System.Collections.Generic.List[string]
    foreach ($item in $items) {
        if ([string]::IsNullOrWhiteSpace($item[1])) {
            [void]$errors.Add("$($item[0]): nenhum arquivo foi selecionado")
        } elseif (-not (Test-Path -LiteralPath $item[1] -PathType Leaf)) {
            [void]$errors.Add("$($item[0]): arquivo não encontrado: $($item[1])")
        }
    }
    if ($errors.Count -gt 0) { throw ($errors -join [Environment]::NewLine) }
    $game = (Resolve-Path -LiteralPath $state.Game.Text).Path
    $original = (Resolve-Path -LiteralPath $state.Original.Text).Path
    $experimental = (Resolve-Path -LiteralPath $state.Experimental.Text).Path
    return [pscustomobject]@{
        Game = $game
        Original = $original
        Experimental = $experimental
        GameHash = Get-Sha256 $game
        OriginalHash = Get-Sha256 $original
        ExperimentalHash = Get-Sha256 $experimental
    }
}

function Prepare-Profile([pscustomobject]$snapshot, [bool]$experimental, [string]$console = 'series-x', [string]$resolution = '1440') {
    if (@('series-x', 'series-s') -notcontains $console) { throw "Console inválido: $console" }
    if (@('1440', '1080to1440', '4k') -notcontains $resolution) { throw "Resolução inválida: $resolution" }
    $profileName = if ($experimental) { 'B-experimental' } else { 'A-original' }
    $runtime = if ($experimental) { $snapshot.Experimental } else { $snapshot.Original }
    $testRoot = Get-TestRoot
    $profileDir = Join-Path $testRoot $profileName
    $homeDir = Join-Path $profileDir 'victory-home'
    $cacheDir = Join-Path $homeDir 'cache'
    $dataDir = Join-Path $homeDir 'data'
    # PowerShell 5.1 can mishandle an array of nested -Path values when the
    # parent does not exist yet. Create each level in order instead.
    foreach ($directory in @($profileDir, $homeDir, $cacheDir, $dataDir)) {
        if (-not (Test-Path -LiteralPath $directory -PathType Container)) {
            New-Item -ItemType Directory -Force -Path $directory | Out-Null
        }
    }
    $configPath = New-IsolatedConfig $profileDir $cacheDir $dataDir
    $menuPath = New-IsolatedMenu $homeDir
    $manifest = Join-Path $profileDir 'launch-manifest.txt'
    @(
        "timestamp=$((Get-Date).ToString('o'))"
        "profile=$profileName"
        'commit=4a404448c15ee43e77794a1991828f8d6e57c543'
        "game=$($snapshot.Game)"
        "game_sha256=$($snapshot.GameHash)"
        "runtime=$runtime"
        "runtime_sha256=$(Get-Sha256 $runtime)"
        "console=$console"
        "resolution=$resolution"
        "internal_rendering=definida pelo perfil $console e --res $resolution --dlss performance"
        'frame_generation=off via --no-framegen-ready'
        'mfg_unlocker=off via VICTORY_MFG_UNLOCKER=0 and --set VICTORY_MFG_UNLOCKER=0'
        'menu_framegen=0 via VICTORY_MENU_FRAMEGEN=0 and --set VICTORY_MENU_FRAMEGEN=0'
        'framegen_overrides=0 via VICTORY_FRAMEGEN=0, VICTORY_FRAMEGEN_X=0, VICTORY_FSR_FRAMEGEN=0'
        'fps=30 via --fps 30'
        'preload=on via --preload'
        'panel=on via --set VICTORY_PANEL=1'
        'dxc=off via VICTORY_INTERNAL_DXC=0 and cleared DXC variables'
        "victory_home=$homeDir"
        "cache_dir=$cacheDir"
        "data_dir=$dataDir"
        "config=$configPath"
        "menu=$menuPath"
        'game_files_modified=false'
    ) | Set-Content -LiteralPath $manifest -Encoding UTF8
    return [pscustomobject]@{ ProfileName = $profileName; Runtime = $runtime; ProfileDir = $profileDir; HomeDir = $homeDir; CacheDir = $cacheDir; DataDir = $dataDir; Config = $configPath; Manifest = $manifest; Console = $console; Resolution = $resolution }
}

function Assert-ProfileNotRunning([string]$profileDir) {
    $pidPath = Join-Path $profileDir 'running.pid'
    if (-not (Test-Path -LiteralPath $pidPath -PathType Leaf)) { return $pidPath }
    $raw = (Get-Content -LiteralPath $pidPath -Raw -ErrorAction SilentlyContinue).Trim()
    $pidValue = 0
    if ([int]::TryParse($raw, [ref]$pidValue) -and $pidValue -gt 0) {
        $existing = Get-Process -Id $pidValue -ErrorAction SilentlyContinue
        if ($existing -and -not $existing.HasExited) {
            throw "Já existe uma execução ativa para este perfil (PID $pidValue). Aguarde o encerramento antes de iniciar outra."
        }
    }
    Remove-Item -LiteralPath $pidPath -Force -ErrorAction SilentlyContinue
    return $pidPath
}

function Assert-NoOtherProfileRunning([string]$testRoot, [string]$currentProfileDir) {
    foreach ($profileName in @('A-original', 'B-experimental')) {
        $profileDir = Join-Path $testRoot $profileName
        if ($profileDir -eq $currentProfileDir) { continue }
        $pidPath = Join-Path $profileDir 'running.pid'
        if (-not (Test-Path -LiteralPath $pidPath -PathType Leaf)) { continue }
        $raw = (Get-Content -LiteralPath $pidPath -Raw -ErrorAction SilentlyContinue).Trim()
        $pidValue = 0
        if ([int]::TryParse($raw, [ref]$pidValue) -and $pidValue -gt 0) {
            $existing = Get-Process -Id $pidValue -ErrorAction SilentlyContinue
            if ($existing -and -not $existing.HasExited) {
                throw "Já existe uma execução ativa no perfil $profileName (PID $pidValue). A execução simultânea de A e B foi bloqueada."
            }
        }
        Remove-Item -LiteralPath $pidPath -Force -ErrorAction SilentlyContinue
    }
}

function Get-ProcessHandleState([System.Diagnostics.Process]$process) {
    try {
        $process.Refresh() | Out-Null
        # Force acquisition of the native process handle while the object is
        # still valid. This also makes ExitCode reliable on Windows
        # PowerShell 5.1 when Start-Process returned a lazy Process wrapper.
        $null = $process.Handle
        return [pscustomobject]@{ Available = $true; Error = $null }
    } catch {
        return [pscustomobject]@{ Available = $false; Error = $_.Exception.Message }
    }
}

function Get-ProcessExitState([System.Diagnostics.Process]$process) {
    try {
        $process.Refresh() | Out-Null
        $code = $process.ExitCode
        if ($null -eq $code) {
            return [pscustomobject]@{ Available = $false; Code = $null; State = 'exit-code-unavailable'; Error = 'ExitCode retornou nulo.' }
        }
        $numericCode = [int]$code
        $state = if ($numericCode -eq 0) { 'success' } else { 'failure' }
        return [pscustomobject]@{ Available = $true; Code = $numericCode; State = $state; Error = $null }
    } catch {
        return [pscustomobject]@{ Available = $false; Code = $null; State = 'exit-code-unavailable'; Error = $_.Exception.Message }
    }
}

function Invoke-DiagnosticProcess([string]$runtime, [string[]]$arguments, [string]$workingDirectory, [string]$stdout, [string]$stderr, [hashtable]$environment, [int]$timeoutSeconds = 30) {
    $saved = @{}
    Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | ForEach-Object {
        $saved[$_.Name] = $_.Value
        Remove-Item "Env:$($_.Name)" -ErrorAction SilentlyContinue
    }
    try {
        foreach ($key in $environment.Keys) { Set-Item "Env:$key" ([string]$environment[$key]) }
        $start = Get-Date
        $process = Start-NonInteractiveProcess $runtime $arguments $workingDirectory $stdout $stderr $timeoutSeconds
        $handleState = Get-ProcessHandleState $process
        $completed = $process.WaitForExit($timeoutSeconds * 1000)
        $helperTimedOut = $process.VictoryTimeoutPath -and (Test-Path -LiteralPath $process.VictoryTimeoutPath -PathType Leaf)
        $timedOut = (-not $completed) -or $helperTimedOut
        if ($timedOut) {
            if ($process.VictoryChildPidPath -and (Test-Path -LiteralPath $process.VictoryChildPidPath -PathType Leaf)) {
                $childPid = 0
                if ([int]::TryParse(([System.IO.File]::ReadAllText($process.VictoryChildPidPath)).Trim(), [ref]$childPid) -and $childPid -gt 0) {
                    Stop-Process -Id $childPid -Force -ErrorAction SilentlyContinue
                }
            }
            try { $process.Kill() } catch { }
            if (-not $process.WaitForExit(2000)) {
                Stop-Process -Id $process.Id -Force -ErrorAction SilentlyContinue
                $process.WaitForExit(2000)
            }
        }
        # WaitForExit without a timeout drains redirected stdout/stderr and
        # guarantees that ExitCode is read before the Process object leaves
        # scope. WARN lines in stderr do not affect this classification.
        $process.WaitForExit()
        $exitState = if ($timedOut) {
            [pscustomobject]@{ Available = $false; Code = $null; State = 'timeout'; Error = 'O processo excedeu o timeout.' }
        } else {
            Get-ProcessExitState $process
        }
        $end = Get-Date
        $stdoutLength = if (Test-Path -LiteralPath $stdout) { (Get-Item -LiteralPath $stdout).Length } else { 0 }
        $stderrLength = if (Test-Path -LiteralPath $stderr) { (Get-Item -LiteralPath $stderr).Length } else { 0 }
        foreach ($path in @($process.VictoryScriptPath, $process.VictoryConfigPath, $process.VictoryTimeoutPath, $process.VictoryChildPidPath)) {
            if ($path -and (Test-Path -LiteralPath $path -PathType Leaf)) {
                Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
            }
        }
        return [pscustomobject]@{
            Arguments = ($arguments -join ' ')
            ExitCode = $exitState.Code
            ExitCodeAvailable = $exitState.Available
            Result = $exitState.State
            ExitCodeError = $exitState.Error
            HandleAvailable = $handleState.Available
            HandleError = $handleState.Error
            TimedOut = ($exitState.State -eq 'timeout')
            ProcessId = $process.Id
            CpuSeconds = [math]::Round($process.TotalProcessorTime.TotalSeconds, 4)
            WallSeconds = [math]::Round(($end - $start).TotalSeconds, 4)
            Stdout = $stdout
            Stderr = $stderr
            StdoutBytes = [int64]$stdoutLength
            StderrBytes = [int64]$stderrLength
        }
    } finally {
        Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item "Env:$($_.Name)" -ErrorAction SilentlyContinue }
        foreach ($key in $saved.Keys) { Set-Item "Env:$key" $saved[$key] }
    }
}

function Start-NonInteractiveProcess([string]$runtime, [string[]]$arguments, [string]$workingDirectory, [string]$stdout, [string]$stderr, [int]$timeoutSeconds = 0) {
    $helperPath = Join-Path $workingDirectory ('.launcher-stream-helper-' + [guid]::NewGuid().ToString('N') + '.ps1')
    $configPath = Join-Path $workingDirectory ('.launcher-stream-config-' + [guid]::NewGuid().ToString('N') + '.json')
    $timeoutPath = Join-Path $workingDirectory ('.launcher-stream-timeout-' + [guid]::NewGuid().ToString('N') + '.txt')
    $childPidPath = Join-Path $workingDirectory ('.launcher-stream-child-' + [guid]::NewGuid().ToString('N') + '.txt')
    $helper = @'
param([Parameter(Mandatory = $true)][string]$ConfigPath)
$ErrorActionPreference = 'Stop'
$config = Get-Content -LiteralPath $ConfigPath -Raw | ConvertFrom-Json
$psi = New-Object System.Diagnostics.ProcessStartInfo
$psi.FileName = [string]$config.Runtime
$psi.Arguments = [string]$config.Arguments
$psi.WorkingDirectory = [string]$config.WorkingDirectory
$psi.UseShellExecute = $false
$psi.CreateNoWindow = $true
$psi.RedirectStandardInput = $true
$psi.RedirectStandardOutput = $true
$psi.RedirectStandardError = $true
$child = New-Object System.Diagnostics.Process
$child.StartInfo = $psi
$null = $child.Start()
[System.IO.File]::WriteAllText([string]$config.ChildPidPath, [string]$child.Id)

# EOF is deliberate: optional launchers cannot wait for an invisible prompt.
$child.StandardInput.Close()
$timeoutMs = [int]$config.TimeoutMs
$timeoutAt = if ($timeoutMs -gt 0) { [DateTime]::UtcNow.AddMilliseconds($timeoutMs) } else { $null }
$timedOut = $false
$utf8 = New-Object System.Text.UTF8Encoding($false)
$outStream = [System.IO.FileStream]::new(
    [string]$config.Stdout,
    [System.IO.FileMode]::Create,
    [System.IO.FileAccess]::Write,
    [System.IO.FileShare]::ReadWrite)
$errStream = [System.IO.FileStream]::new(
    [string]$config.Stderr,
    [System.IO.FileMode]::Create,
    [System.IO.FileAccess]::Write,
    [System.IO.FileShare]::ReadWrite)
$outWriter = [System.IO.StreamWriter]::new($outStream, $utf8)
$errWriter = [System.IO.StreamWriter]::new($errStream, $utf8)
$outWriter.AutoFlush = $true
$errWriter.AutoFlush = $true
$outBuffer = New-Object char[] 1
$errBuffer = New-Object char[] 1
$outTask = $child.StandardOutput.ReadAsync($outBuffer, 0, 1)
$errTask = $child.StandardError.ReadAsync($errBuffer, 0, 1)
$outDone = $false
$errDone = $false
try {
    while (-not ($outDone -and $errDone)) {
        if (-not $timedOut -and $timeoutAt -and [DateTime]::UtcNow -ge $timeoutAt) {
            try { $child.Kill() } catch { }
            $timedOut = $true
        }
        if (-not $outDone -and $outTask.IsCompleted) {
            $count = $outTask.Result
            if ($count -eq 0) { $outDone = $true } else {
                $outWriter.Write($outBuffer, 0, $count)
                $outTask = $child.StandardOutput.ReadAsync($outBuffer, 0, 1)
            }
        }
        if (-not $errDone -and $errTask.IsCompleted) {
            $count = $errTask.Result
            if ($count -eq 0) { $errDone = $true } else {
                $errWriter.Write($errBuffer, 0, $count)
                $errTask = $child.StandardError.ReadAsync($errBuffer, 0, 1)
            }
        }
        if (-not (($outTask.IsCompleted) -or ($errTask.IsCompleted))) {
            Start-Sleep -Milliseconds 5
        }
    }
    $child.WaitForExit()
    if ($timedOut) {
        [System.IO.File]::WriteAllText([string]$config.TimeoutPath, 'timeout')
        $code = 124
    } else {
        $code = $child.ExitCode
    }
} finally {
    $outWriter.Dispose()
    $errWriter.Dispose()
    $child.Dispose()
}
exit ([int]$code)
'@
    $config = [pscustomobject]@{
        Runtime = $runtime
        Arguments = ($arguments -join ' ')
        WorkingDirectory = $workingDirectory
        Stdout = $stdout
        Stderr = $stderr
        TimeoutMs = [int]$timeoutSeconds * 1000
        TimeoutPath = $timeoutPath
        ChildPidPath = $childPidPath
    }
    try {
        $helper | Set-Content -LiteralPath $helperPath -Encoding UTF8
        $config | ConvertTo-Json -Compress | Set-Content -LiteralPath $configPath -Encoding UTF8
        $powershell = Join-Path $PSHOME 'powershell.exe'
        $process = Start-Process -FilePath $powershell -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Quote-Argument $helperPath), '-ConfigPath', (Quote-Argument $configPath)) -WorkingDirectory $workingDirectory -WindowStyle Hidden -PassThru
        $process | Add-Member -NotePropertyName VictoryScriptPath -NotePropertyValue $helperPath
        $process | Add-Member -NotePropertyName VictoryConfigPath -NotePropertyValue $configPath
        $process | Add-Member -NotePropertyName VictoryTimeoutPath -NotePropertyValue $timeoutPath
        $process | Add-Member -NotePropertyName VictoryChildPidPath -NotePropertyValue $childPidPath
        return $process
    } catch {
        foreach ($path in @($helperPath, $configPath, $timeoutPath, $childPidPath)) {
            if (Test-Path -LiteralPath $path -PathType Leaf) { Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue }
        }
        throw
    }
}

function Update-LogMonitor([hashtable]$state) {
    $processExited = $false
    if ($state.LogProcess) {
        try {
            $state.LogProcess.Refresh()
            $processExited = $state.LogProcess.HasExited
            if ($processExited) {
                $state.LogProcess.WaitForExit()
            }
        } catch { }
    }
    foreach ($entry in @(
        [pscustomobject]@{ Path = $state.StdoutLog; Label = 'stdout' }
        [pscustomobject]@{ Path = $state.StderrLog; Label = 'stderr' }
    )) {
        if ([string]::IsNullOrWhiteSpace([string]$entry.Path) -or -not (Test-Path -LiteralPath $entry.Path -PathType Leaf)) { continue }
        try {
            $text = [System.IO.File]::ReadAllText($entry.Path)
            $offset = [int]$state.LogOffsets[$entry.Path]
            if ($text.Length -lt $offset) { $offset = 0 }
            if ($text.Length -gt $offset) {
                $delta = $text.Substring($offset)
                $state.LogOffsets[$entry.Path] = $text.Length
                $scanText = [string]$state.PromptScanTail[$entry.Path] + $delta
                foreach ($line in ($delta -split "`r?`n")) {
                    if ([string]::IsNullOrWhiteSpace($line)) { continue }
                    Write-Status $state ("[{0}] {1}" -f $entry.Label, $line)
                }
                if ($scanText -match '(?i)(turn .*\?|\[[yYnN](?:/[yYnN])?\]|press enter|download .* now\?|press .* to close|stdin|input)') {
                    Write-Status $state '[PROMPT] Pergunta interativa detectada no log; o processo pode estar aguardando entrada.'
                }
                $state.PromptScanTail[$entry.Path] = if ($scanText.Length -gt 512) { $scanText.Substring($scanText.Length - 512) } else { $scanText }
            }
        } catch {
            # The child can be writing the file at this instant. Retry on the
            # next timer tick instead of treating a transient sharing error as
            # a launcher failure.
        }
    }
    if ($processExited) {
        try {
            $state.LogTimer.Stop()
            $state.LogTimer.Dispose()
            $state.LogTimer = $null
            foreach ($path in @($state.LogProcess.VictoryScriptPath, $state.LogProcess.VictoryConfigPath)) {
                if ($path -and (Test-Path -LiteralPath $path -PathType Leaf)) {
                    Remove-Item -LiteralPath $path -Force -ErrorAction SilentlyContinue
                }
            }
            Write-Status $state ("Processo encerrou; logs finais preservados em stdout.log e stderr.log (exit={0})." -f $state.LogProcess.ExitCode)
        } catch { }
    }
}

function Start-LogMonitor([hashtable]$state, [string]$stdout, [string]$stderr, [System.Diagnostics.Process]$process) {
    if ($state.LogTimer) {
        $state.LogTimer.Stop()
        $state.LogTimer.Dispose()
    }
    $state.StdoutLog = $stdout
    $state.StderrLog = $stderr
    $state.LogProcess = $process
    $state.LogOffsets = @{}
    $state.PromptScanTail = @{}
    $state.LogOffsets[$stdout] = 0
    $state.LogOffsets[$stderr] = 0
    $state.PromptScanTail[$stdout] = ''
    $state.PromptScanTail[$stderr] = ''
    $state.LogTimer = New-Object System.Windows.Forms.Timer
    $state.LogTimer.Interval = 250
    $state.LogTimer.Add_Tick(({
        Update-LogMonitor $state
    }.GetNewClosure()))
    $state.LogTimer.Start()
    Write-Status $state 'Logs em tempo real habilitados para stdout e stderr.'
}

function Invoke-StreamTransportSelfTest {
    $root = Join-Path ([System.IO.Path]::GetTempPath()) ('victory-launcher-stream-test-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force -Path $root | Out-Null
    try {
        $cases = @(
            [pscustomobject]@{ Name = 'success'; Code = 0 }
            [pscustomobject]@{ Name = 'failure'; Code = 1 }
        )
        foreach ($case in $cases) {
            $stdout = Join-Path $root ($case.Name + '.stdout.log')
            $stderr = Join-Path $root ($case.Name + '.stderr.log')
            $command = "[Console]::Out.Write('Download them now? [Y/n]'); [Console]::Error.Write('synthetic stderr'); exit $($case.Code)"
            $arguments = @('-NoProfile', '-Command', (Quote-Argument $command))
            $process = Start-NonInteractiveProcess (Join-Path $PSHOME 'powershell.exe') $arguments $root $stdout $stderr
            if (-not $process.WaitForExit(15000)) {
                try { $process.Kill() } catch { }
                $process.WaitForExit()
                throw "Teste sintético $($case.Name) excedeu o timeout."
            }
            $exitState = Get-ProcessExitState $process
            if (-not $exitState.Available -or $exitState.Code -ne $case.Code) {
                throw "Teste sintético $($case.Name) retornou um código inesperado: $($exitState.Code)."
            }
            $outText = if (Test-Path -LiteralPath $stdout) { [System.IO.File]::ReadAllText($stdout) } else { '' }
            $errText = if (Test-Path -LiteralPath $stderr) { [System.IO.File]::ReadAllText($stderr) } else { '' }
            if ($outText.IndexOf('Download them now? [Y/n]', [System.StringComparison]::Ordinal) -lt 0 -or
                $errText.IndexOf('synthetic stderr', [System.StringComparison]::Ordinal) -lt 0) {
                throw "Teste sintético $($case.Name) não capturou stdout/stderr sem quebra de linha. stdout=<$outText> stderr=<$errText>"
            }
        }
        $monitorOut = Join-Path $root 'monitor.stdout.log'
        $monitorErr = Join-Path $root 'monitor.stderr.log'
        $monitorCommand = "[Console]::Out.Write('Turn MFG Unlocker on? [y/N]'); Start-Sleep -Seconds 1; exit 0"
        $monitorProcess = Start-NonInteractiveProcess (Join-Path $PSHOME 'powershell.exe') @('-NoProfile', '-Command', (Quote-Argument $monitorCommand)) $root $monitorOut $monitorErr
        $monitorStatus = New-Object System.Windows.Forms.RichTextBox
        $monitorState = @{
            Status = $monitorStatus
            LogTimer = $null
            LogProcess = $monitorProcess
            StdoutLog = $monitorOut
            StderrLog = $monitorErr
            LogOffsets = @{}
            PromptScanTail = @{}
        }
        Start-LogMonitor $monitorState $monitorOut $monitorErr $monitorProcess
        $deadline = (Get-Date).AddSeconds(10)
        while ((Get-Date) -lt $deadline -and -not $monitorProcess.HasExited) {
            # Drive the same UI-thread routine directly as a deterministic
            # regression check; the real launcher also receives it from the
            # WinForms timer above.
            Update-LogMonitor $monitorState
            [System.Windows.Forms.Application]::DoEvents()
            Start-Sleep -Milliseconds 50
        }
        if (-not $monitorProcess.HasExited) {
            try { $monitorProcess.Kill() } catch { }
            $monitorProcess.WaitForExit()
            throw 'Teste sintético do timer de logs excedeu o timeout.'
        }
        Update-LogMonitor $monitorState
        [System.Windows.Forms.Application]::DoEvents()
        if ($monitorStatus.Text.IndexOf('[PROMPT]', [System.StringComparison]::Ordinal) -lt 0) {
            $monitorText = if (Test-Path -LiteralPath $monitorOut) { [System.IO.File]::ReadAllText($monitorOut) } else { '' }
            throw "O timer não detectou o prompt sem quebra de linha. status=<$($monitorStatus.Text)> file=<$monitorText>"
        }
        if ($monitorState.LogTimer) {
            $monitorState.LogTimer.Stop()
            $monitorState.LogTimer.Dispose()
        }
        $monitorStatus.Dispose()
        return $true
    } finally {
        if (Test-Path -LiteralPath $root -PathType Container) {
            Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction SilentlyContinue
        }
    }
}

if ($SelfTestStreams) {
    try {
        if (-not (Invoke-StreamTransportSelfTest)) { throw 'Teste de transporte não aprovado.' }
        Write-Output 'STREAM_SELFTEST=0'
        exit 0
    } catch {
        Write-Error ("STREAM_SELFTEST falhou: {0}`r`n{1}" -f $_.Exception.Message, $_.ScriptStackTrace)
        exit 1
    }
}

function Invoke-GpuDiagnostic([hashtable]$state) {
    $runtime = [string]$state.Experimental.Text
    if ([string]::IsNullOrWhiteSpace($runtime) -or -not (Test-Path -LiteralPath $runtime -PathType Leaf)) {
        throw 'Selecione um runtime experimental existente antes do diagnóstico GPU.'
    }
    $streamline = Get-StreamlineInfo $repo
    if (-not $streamline.Valid) {
        throw ('NVIDIA Streamline inválido ou incompleto. Diretório: {0}; ausentes: {1}' -f $streamline.Path, ($streamline.Missing -join ', '))
    }
    $testRoot = Get-TestRoot
    $diagDir = Join-Path $testRoot 'B-gpu-diagnostic'
    $homeDir = Join-Path $diagDir 'victory-home'
    $cacheDir = Join-Path $homeDir 'cache'
    $dataDir = Join-Path $homeDir 'data'
    foreach ($directory in @($diagDir, $homeDir, $cacheDir, $dataDir)) {
        if (-not (Test-Path -LiteralPath $directory -PathType Container)) { New-Item -ItemType Directory -Force -Path $directory | Out-Null }
    }
    $configPath = New-IsolatedConfig $diagDir $cacheDir $dataDir
    $configStdout = Join-Path $diagDir 'config.stdout.log'
    $configStderr = Join-Path $diagDir 'config.stderr.log'
    $stdout = Join-Path $diagDir 'upscaler-check.stdout.log'
    $stderr = Join-Path $diagDir 'upscaler-check.stderr.log'
    $streamlineLogDir = Join-Path $diagDir 'streamline-log'
    if (-not (Test-Path -LiteralPath $streamlineLogDir -PathType Container)) { New-Item -ItemType Directory -Force -Path $streamlineLogDir | Out-Null }
    $runtimeSha = Get-Sha256 $runtime
    $environment = @{
        VICTORY_CONFIG = $configPath
        VICTORY_HOME = $homeDir
        VICTORY_CACHE_DIR = $cacheDir
        VICTORY_DATA_DIR = $dataDir
        VICTORY_STREAMLINE_DIR = $streamline.Path
        VICTORY_STREAMLINE_LOG = $streamlineLogDir
        VICTORY_DLSS = '1'
        VICTORY_DLSS_MODE = 'performance'
        VICTORY_FRAMEGEN = '0'
        VICTORY_FRAMEGEN_X = '0'
        VICTORY_MFG_UNLOCKER = '0'
        VICTORY_MENU_FRAMEGEN = '0'
        VICTORY_FSR_FRAMEGEN = '0'
        VICTORY_INTERNAL_DXC = '0'
        VICTORY_LOG_FILE = (Join-Path $diagDir 'victory.log')
    }
    $manifest = Join-Path $diagDir 'diagnostic-manifest.txt'
    @(
        "timestamp=$((Get-Date).ToString('o'))"
        "runtime=$runtime"
        "runtime_sha256=$runtimeSha"
        "working_directory=$diagDir"
        "config=$configPath"
        "VICTORY_STREAMLINE_DIR=$($streamline.Path)"
        "VICTORY_STREAMLINE_LOG=$streamlineLogDir"
        'VICTORY_DLSS=1'
        'VICTORY_DLSS_MODE=performance'
        'VICTORY_FRAMEGEN=0'
        'VICTORY_MFG_UNLOCKER=0'
        'VICTORY_MENU_FRAMEGEN=0'
        'VICTORY_FSR_FRAMEGEN=0'
        'VICTORY_INTERNAL_DXC=0'
        "timeout_seconds=$GpuDiagnosticTimeoutSeconds"
        'diagnostic=upscaler-check --device'
        'game_started=false'
    ) + @($streamline.Files | ForEach-Object { "dependency=$($_.Name)|$($_.Path)|$($_.Length)|$($_.Sha256)" }) | Set-Content -LiteralPath $manifest -Encoding UTF8
    Write-Status $state "Diagnóstico: runtime=$runtime"
    Write-Status $state "Diagnóstico: SHA-256=$runtimeSha"
    Write-Status $state "Streamline usado: $($streamline.Path)"
    Write-Status $state "Config isolada: $configPath"
    Write-Status $state "Diretório de trabalho: $diagDir"
    $configResult = Invoke-DiagnosticProcess $runtime @('config') $diagDir $configStdout $configStderr $environment $GpuDiagnosticTimeoutSeconds
    Add-Content -LiteralPath $manifest -Value ("config_result={0}|exit_code={1}|exit_available={2}|handle={3}|stdout_bytes={4}|stderr_bytes={5}" -f $configResult.Result, $configResult.ExitCode, $configResult.ExitCodeAvailable, $configResult.HandleAvailable, $configResult.StdoutBytes, $configResult.StderrBytes)
    Write-Status $state "Preflight config: resultado=$($configResult.Result), exit=$($configResult.ExitCode), disponivel=$($configResult.ExitCodeAvailable), handle=$($configResult.HandleAvailable), CPU=$($configResult.CpuSeconds)s, stdout=$($configResult.StdoutBytes)B, stderr=$($configResult.StderrBytes)B"
    $deviceResult = Invoke-DiagnosticProcess $runtime @('upscaler-check', '--device') $diagDir $stdout $stderr $environment $GpuDiagnosticTimeoutSeconds
    Add-Content -LiteralPath $manifest -Value ("gpu_result={0}|exit_code={1}|exit_available={2}|handle={3}|stdout_bytes={4}|stderr_bytes={5}" -f $deviceResult.Result, $deviceResult.ExitCode, $deviceResult.ExitCodeAvailable, $deviceResult.HandleAvailable, $deviceResult.StdoutBytes, $deviceResult.StderrBytes)
    Write-Status $state "GPU diagnostic: resultado=$($deviceResult.Result), exit=$($deviceResult.ExitCode), disponivel=$($deviceResult.ExitCodeAvailable), handle=$($deviceResult.HandleAvailable), PID=$($deviceResult.ProcessId), CPU=$($deviceResult.CpuSeconds)s, wall=$($deviceResult.WallSeconds)s"
    Write-Status $state "Redirecionamento: stdout=$stdout ($($deviceResult.StdoutBytes)B); stderr=$stderr ($($deviceResult.StderrBytes)B)"
    if ($configResult.Result -eq 'success') {
        Write-Status $state 'Preflight config aprovado.'
    } elseif ($configResult.Result -eq 'exit-code-unavailable') {
        Write-Status $state ("Preflight config inconclusivo: código indisponível. {0}" -f $configResult.ExitCodeError)
    } else {
        Write-Status $state "Preflight config não aprovado: resultado=$($configResult.Result)."
    }
    if ($deviceResult.Result -eq 'success') {
        Write-Status $state 'GPU diagnostic aprovado; nenhum jogo foi iniciado.'
    } elseif ($deviceResult.Result -eq 'exit-code-unavailable') {
        Write-Status $state ("GPU diagnostic inconclusivo: código indisponível. {0}" -f $deviceResult.ExitCodeError)
    } elseif ($deviceResult.Result -eq 'timeout') {
        Write-Status $state 'GPU diagnostic excedeu o timeout; consulte stdout/stderr. Isso não é tratado como sucesso.'
    } else {
        Write-Status $state "GPU diagnostic falhou com exit=$($deviceResult.ExitCode); consulte stdout/stderr e o manifesto."
    }
    if ($deviceResult.StdoutBytes -eq 0 -and $deviceResult.StderrBytes -eq 0) {
        Write-Status $state 'Observação: logs vazios com CPU muito baixa indicam término antes da inicialização do dispositivo; o exit code e o manifesto registram o ponto de falha.'
    }
    return [pscustomobject]@{ ConfigResult = $configResult; DeviceResult = $deviceResult; Manifest = $manifest }
}

$form = New-Object System.Windows.Forms.Form
$form.Text = 'Victory - teste de gameplay isolado (A/B)'
$form.ClientSize = New-Size 950 720
$form.MinimumSize = New-Size 950 720
$form.StartPosition = 'CenterScreen'
$form.AutoScaleMode = [System.Windows.Forms.AutoScaleMode]::Font
$form.AutoScroll = $true

$ui = @{}
$ui.Form = $form

$form.Controls.Add((New-Label 'Executável autorizado do jogo' 24 20 235 25))
$ui.Game = New-TextBox 265 18 540
$form.Controls.Add($ui.Game)
Add-FilePicker $ui 'Game' 'Selecione o executável autorizado do jogo' | Out-Null

$form.Controls.Add((New-Label 'Runtime V28 original (perfil A)' 24 62 235 25))
$ui.Original = New-TextBox 265 60 540
$form.Controls.Add($ui.Original)
Add-FilePicker $ui 'Original' 'Selecione o runtime original V28' | Out-Null

$form.Controls.Add((New-Label 'Runtime experimental (perfil B)' 24 104 235 25))
$ui.Experimental = New-TextBox 265 102 540
$experimentalDefault = Join-Path $repo 'target\diag\victory.exe'
if (Test-Path -LiteralPath $experimentalDefault -PathType Leaf) { $ui.Experimental.Text = $experimentalDefault }
$form.Controls.Add($ui.Experimental)
Add-FilePicker $ui 'Experimental' 'Selecione o runtime experimental' | Out-Null

$form.Controls.Add((New-Label 'Build B' 610 146 65 25))
$ui.ExperimentalBuild = New-Object System.Windows.Forms.ComboBox
$ui.ExperimentalBuild.Location = New-Point 675 144
$ui.ExperimentalBuild.Size = New-Size 135 25
$ui.ExperimentalBuild.DropDownStyle = [System.Windows.Forms.ComboBoxStyle]::DropDownList
[void]$ui.ExperimentalBuild.Items.Add('Release')
[void]$ui.ExperimentalBuild.Items.Add('DIAG')
$ui.ExperimentalBuild.SelectedIndex = 1
$form.Controls.Add($ui.ExperimentalBuild)

$form.Controls.Add((New-Label 'Perfil selecionado' 24 146 235 25))
$ui.Profile = New-Object System.Windows.Forms.ComboBox
$ui.Profile.Location = New-Point 265 144
$ui.Profile.Size = New-Size 320 25
$ui.Profile.DropDownStyle = [System.Windows.Forms.ComboBoxStyle]::DropDownList
[void]$ui.Profile.Items.Add('A - V28 original')
[void]$ui.Profile.Items.Add('B - experimental atual')
$ui.Profile.SelectedIndex = 1
$form.Controls.Add($ui.Profile)

$ui.Borderless = New-Object System.Windows.Forms.CheckBox
$ui.Borderless.Text = 'Borderless'
$ui.Borderless.Location = New-Point 820 144
$ui.Borderless.Size = New-Size 100 25
$ui.Borderless.Checked = $true
$form.Controls.Add($ui.Borderless)

$config = New-Object System.Windows.Forms.GroupBox
$config.Text = 'Configuração fixa e equivalente'
$config.Location = New-Point 24 190
$config.Size = New-Size 896 115
$config.Anchor = [System.Windows.Forms.AnchorStyles]::Top -bor [System.Windows.Forms.AnchorStyles]::Left -bor [System.Windows.Forms.AnchorStyles]::Right
$form.Controls.Add($config)
$config.Controls.Add((New-Label 'Renderização interna' 16 25 150 25))
$config.Controls.Add((New-Label '1280x720 via DLSS Performance' 170 25 255 25))
$config.Controls.Add((New-Label 'Frame Generation' 16 53 150 25))
$config.Controls.Add((New-Label 'Desligado (--no-framegen-ready)' 170 53 255 25))
$config.Controls.Add((New-Label 'Limite / painel' 450 25 115 25))
$config.Controls.Add((New-Label '30 FPS / F3 habilitado' 570 25 260 25))
$config.Controls.Add((New-Label 'Shaders / DXC' 450 53 115 25))
$config.Controls.Add((New-Label 'Pré-compilar / DXC desligado' 570 53 260 25))
$config.Controls.Add((New-Label 'Console alvo' 16 81 150 25))
$ui.Console = New-Object System.Windows.Forms.ComboBox
$ui.Console.Location = New-Point 170 79
$ui.Console.Size = New-Size 180 25
$ui.Console.DropDownStyle = [System.Windows.Forms.ComboBoxStyle]::DropDownList
[void]$ui.Console.Items.Add('Xbox Series X')
[void]$ui.Console.Items.Add('Xbox Series S')
$ui.Console.SelectedIndex = 0
$config.Controls.Add($ui.Console)
$config.Controls.Add((New-Label 'Resolução' 370 81 90 25))
$ui.Resolution = New-Object System.Windows.Forms.ComboBox
$ui.Resolution.Location = New-Point 465 79
$ui.Resolution.Size = New-Size 180 25
$ui.Resolution.DropDownStyle = [System.Windows.Forms.ComboBoxStyle]::DropDownList
[void]$ui.Resolution.Items.Add('1440 (2560x1440)')
[void]$ui.Resolution.Items.Add('1080to1440 (1920x1080)')
[void]$ui.Resolution.Items.Add('4k (3840x2160)')
$ui.Resolution.SelectedIndex = 0
$config.Controls.Add($ui.Resolution)
$config.Controls.Add((New-Label 'Borderless pelo botão/checkbox' 660 81 210 25))

$ui.Status = New-Object System.Windows.Forms.RichTextBox
$ui.Status.Location = New-Point 24 325
$ui.Status.Size = New-Size 896 245
$ui.Status.Anchor = [System.Windows.Forms.AnchorStyles]::Top -bor [System.Windows.Forms.AnchorStyles]::Bottom -bor [System.Windows.Forms.AnchorStyles]::Left -bor [System.Windows.Forms.AnchorStyles]::Right
$ui.Status.ReadOnly = $true
$ui.Status.Font = [System.Drawing.Font]::new('Consolas', 9)
$ui.Status.BackColor = [System.Drawing.Color]::White
$form.Controls.Add($ui.Status)

$experimentalBuildHandler = {
    $relative = if ($ui.ExperimentalBuild.SelectedIndex -eq 0) { 'target\release\victory.exe' } else { 'target\diag\victory.exe' }
    $candidate = Join-Path $repo $relative
    if (Test-Path -LiteralPath $candidate -PathType Leaf) {
        $ui.Experimental.Text = $candidate
        Write-Status $ui ("Build B selecionado: {0} ({1})" -f $ui.ExperimentalBuild.SelectedItem, $candidate)
    } else {
        Write-Status $ui ("Build B selecionado, mas ausente: {0}" -f $candidate)
    }
}.GetNewClosure()
$ui.ExperimentalBuild.Add_SelectedIndexChanged($experimentalBuildHandler)

$ui.Prepare = New-Object System.Windows.Forms.Button
$ui.Prepare.Text = 'Preparar perfil (não iniciar)'
$ui.Prepare.Location = New-Point 24 595
$ui.Prepare.Size = New-Size 220 38
$ui.Prepare.Anchor = [System.Windows.Forms.AnchorStyles]::Bottom -bor [System.Windows.Forms.AnchorStyles]::Left
$form.Controls.Add($ui.Prepare)

$ui.Verify = New-Object System.Windows.Forms.Button
$ui.Verify.Text = 'Verificar arquivos e hashes'
$ui.Verify.Location = New-Point 255 595
$ui.Verify.Size = New-Size 220 38
$ui.Verify.Anchor = [System.Windows.Forms.AnchorStyles]::Bottom -bor [System.Windows.Forms.AnchorStyles]::Left
$form.Controls.Add($ui.Verify)

$ui.Start = New-Object System.Windows.Forms.Button
$ui.Start.Text = 'Iniciar perfil selecionado'
$ui.Start.Location = New-Point 486 595
$ui.Start.Size = New-Size 205 38
$ui.Start.Anchor = [System.Windows.Forms.AnchorStyles]::Bottom -bor [System.Windows.Forms.AnchorStyles]::Left
$form.Controls.Add($ui.Start)

$ui.Close = New-Object System.Windows.Forms.Button
$ui.Close.Text = 'Fechar'
$ui.Close.Location = New-Point 820 645
$ui.Close.Size = New-Size 100 38
$ui.Close.Anchor = [System.Windows.Forms.AnchorStyles]::Bottom -bor [System.Windows.Forms.AnchorStyles]::Right
$form.Controls.Add($ui.Close)

$ui.GpuDiag = New-Object System.Windows.Forms.Button
$ui.GpuDiag.Text = 'Diagnóstico GPU (sem jogo)'
$ui.GpuDiag.Location = New-Point 24 645
$ui.GpuDiag.Size = New-Size 260 38
$ui.GpuDiag.Anchor = [System.Windows.Forms.AnchorStyles]::Bottom -bor [System.Windows.Forms.AnchorStyles]::Left
$form.Controls.Add($ui.GpuDiag)

$ui.Export = New-Object System.Windows.Forms.Button
$ui.Export.Text = 'Exportar diagnóstico'
$ui.Export.Location = New-Point 300 645
$ui.Export.Size = New-Size 260 38
$ui.Export.Anchor = [System.Windows.Forms.AnchorStyles]::Bottom -bor [System.Windows.Forms.AnchorStyles]::Left
$form.Controls.Add($ui.Export)

$verifyHandler = {
    $ui.Verify.Enabled = $false
    try {
        $snapshot = Get-InputSnapshot $ui
        $ui.Status.Clear()
        Write-Status $ui "Jogo:         $($snapshot.Game)"
        Write-Status $ui "SHA-256 jogo: $($snapshot.GameHash)"
        Write-Status $ui "Original:     $($snapshot.Original)"
        Write-Status $ui "SHA-256 orig: $($snapshot.OriginalHash)"
        Write-Status $ui "Experimental: $($snapshot.Experimental)"
        Write-Status $ui "SHA-256 exp.: $($snapshot.ExperimentalHash)"
        if ($snapshot.ExperimentalHash -eq $expectedExperimentalSha256) { Write-Status $ui 'DIAG confere com o hash registrado após --non-interactive.' }
        else { Write-Status $ui 'ATENÇÃO: o DIAG difere do hash registrado após --non-interactive.' }
        $streamline = Get-StreamlineInfo $repo
        if ($streamline.Valid) {
            Write-Status $ui "Streamline usado: $($streamline.Path)"
            foreach ($file in $streamline.Files) { Write-Status $ui ("  {0}: {1} bytes, SHA-256 {2}" -f $file.Name, $file.Length, $file.Sha256) }
            Write-Status $ui 'DLSS Performance disponível; Frame Generation permanece desligado.'
        } else {
            Write-Status $ui ("ATENÇÃO: Streamline inválido. Diretório: {0}; ausentes: {1}" -f $streamline.Path, ($streamline.Missing -join ', '))
        }
        Write-Status $ui 'Verificação concluída. Nenhum processo foi iniciado.'
    } catch { Show-Error $ui 'Falha na verificação' $_ }
    finally { $ui.Verify.Enabled = $true }
}.GetNewClosure()
$ui.Verify.Add_Click($verifyHandler)

$prepareHandler = {
    $ui.Prepare.Enabled = $false
    try {
        $snapshot = Get-InputSnapshot $ui
        $console = if ($ui.Console.SelectedIndex -eq 1) { 'series-s' } else { 'series-x' }
        $resolution = @('1440', '1080to1440', '4k')[$ui.Resolution.SelectedIndex]
        $prepared = Prepare-Profile $snapshot ($ui.Profile.SelectedIndex -eq 1) $console $resolution
        Write-Status $ui "Perfil preparado: $($prepared.ProfileName), $($prepared.Console), resolução $($prepared.Resolution)"
        Write-Status $ui "Manifesto: $($prepared.Manifest)"
        Write-Status $ui 'Nenhum processo foi iniciado; caches e logs estão isolados.'
    } catch { Show-Error $ui 'Falha ao preparar o perfil' $_ }
    finally { $ui.Prepare.Enabled = $true }
}.GetNewClosure()
$ui.Prepare.Add_Click($prepareHandler)

$startHandler = {
    $ui.Start.Enabled = $false
    try {
        $snapshot = Get-InputSnapshot $ui
        $console = if ($ui.Console.SelectedIndex -eq 1) { 'series-s' } else { 'series-x' }
        $resolution = @('1440', '1080to1440', '4k')[$ui.Resolution.SelectedIndex]
        $prepared = Prepare-Profile $snapshot ($ui.Profile.SelectedIndex -eq 1) $console $resolution
        $pidPath = Assert-ProfileNotRunning $prepared.ProfileDir
        Assert-NoOtherProfileRunning (Get-TestRoot) $prepared.ProfileDir
        $runDir = Join-Path $prepared.ProfileDir 'runs'
        if (-not (Test-Path -LiteralPath $runDir -PathType Container)) { New-Item -ItemType Directory -Force -Path $runDir | Out-Null }
        $runId = (Get-Date).ToString('yyyyMMdd-HHmmss-fff')
        $stdout = Join-Path $runDir ($runId + '.stdout.log')
        $stderr = Join-Path $runDir ($runId + '.stderr.log')
        $saved = @{}
        Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | ForEach-Object { $saved[$_.Name] = $_.Value; Remove-Item "Env:$($_.Name)" -ErrorAction SilentlyContinue }
        try {
            $env:VICTORY_HOME = $prepared.HomeDir
            $env:VICTORY_CONFIG = $prepared.Config
            $env:VICTORY_CACHE_DIR = $prepared.CacheDir
            $env:VICTORY_DATA_DIR = $prepared.DataDir
            $env:VICTORY_GAME_DIR = Split-Path -Parent $snapshot.Game
            $env:VICTORY_PANEL = '1'
            $env:VICTORY_INTERNAL_DXC = '0'
            $env:VICTORY_MFG_UNLOCKER = '0'
            $env:VICTORY_MENU_FRAMEGEN = '0'
            $env:VICTORY_FRAMEGEN = '0'
            $env:VICTORY_FRAMEGEN_X = '0'
            $env:VICTORY_FSR_FRAMEGEN = '0'
            $streamline = Get-StreamlineInfo $repo
            if (-not $streamline.Valid) { throw ('NVIDIA Streamline inválido. Diretório: {0}; ausentes: {1}' -f $streamline.Path, ($streamline.Missing -join ', ')) }
            $env:VICTORY_STREAMLINE_DIR = $streamline.Path
            Add-Content -LiteralPath $prepared.Manifest -Value ("streamline_dir={0}`r`nstreamline_sl_interposer={1}" -f $streamline.Path, (Join-Path $streamline.Path 'sl.interposer.dll'))
            $arguments = @(
                'play', (Quote-Argument $snapshot.Game)
            )
            if ($console -eq 'series-s') { $arguments += '--series-s' }
            $arguments += @(
                '--res', $resolution, '--dlss', 'performance', '--no-framegen-ready', '--fps', '30', '--preload',
                '--set', 'VICTORY_PANEL=1',
                '--set', 'VICTORY_MFG_UNLOCKER=0',
                '--set', 'VICTORY_MENU_FRAMEGEN=0',
                '--set', 'VICTORY_FRAMEGEN=0',
                '--set', 'VICTORY_FRAMEGEN_X=0',
                '--set', 'VICTORY_FSR_FRAMEGEN=0'
            )
            if ($ui.Profile.SelectedIndex -eq 1) {
                $arguments += '--non-interactive'
                Add-Content -LiteralPath $prepared.Manifest -Value 'non_interactive=on (experimental profile only)'
            }
            $process = Start-NonInteractiveProcess $prepared.Runtime $arguments $prepared.ProfileDir $stdout $stderr
            Set-Content -LiteralPath $pidPath -Value ([string]$process.Id) -Encoding ASCII
            $launchHandle = Get-ProcessHandleState $process
            $launchExit = $null
            if ($process.HasExited) { $launchExit = Get-ProcessExitState $process }
            Add-Content -LiteralPath $prepared.Manifest -Value ("run_id={0}`r`nconsole={1}`r`nresolution={2}`r`nstdout={3}`r`nstderr={4}`r`nlaunch_pid={5}`r`nlaunch_handle_available={6}`r`nlaunch_handle_error={7}`r`nlaunch_exit_state={8}`r`nlaunch_exit_code={9}" -f $runId, $console, $resolution, $stdout, $stderr, $process.Id, $launchHandle.Available, $launchHandle.Error, $(if ($launchExit) { $launchExit.State } else { 'running' }), $(if ($launchExit) { $launchExit.Code } else { '' }))
            Start-LogMonitor $ui $stdout $stderr $process
        } finally {
            Get-ChildItem Env:VICTORY_* -ErrorAction SilentlyContinue | ForEach-Object { Remove-Item "Env:$($_.Name)" -ErrorAction SilentlyContinue }
            foreach ($key in $saved.Keys) { Set-Item "Env:$key" $saved[$key] }
        }
        if ($launchExit -and $launchExit.State -eq 'exit-code-unavailable') {
            Write-Status $ui "Perfil terminou, mas o código de saída está indisponível: $($launchExit.Error)"
        } elseif ($launchExit) {
            Write-Status $ui "Perfil terminou imediatamente: resultado=$($launchExit.State), exit=$($launchExit.Code)."
        } else {
            Write-Status $ui "Perfil iniciado: $($prepared.ProfileName), PID $($process.Id), handle=$($launchHandle.Available)."
        }
        Write-Status $ui "Logs: $stdout / $stderr"
        if ($ui.Borderless.Checked) {
            $fullscreen = Join-Path $repo 'scripts\fullscreen.ps1'
            if (Test-Path -LiteralPath $fullscreen) {
                Start-Process -FilePath 'powershell.exe' -ArgumentList @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', (Quote-Argument $fullscreen)) -WindowStyle Hidden
                Write-Status $ui 'Helper borderless iniciado; ele aguarda a janela do jogo.'
            }
        }
    } catch { Show-Error $ui 'Falha ao iniciar o perfil' $_ }
    finally { $ui.Start.Enabled = $true }
}.GetNewClosure()
$ui.Start.Add_Click($startHandler)

$gpuDiagHandler = {
    try {
        $ui.GpuDiag.Enabled = $false
        $ui.LastGpuDiagnosticResult = Invoke-GpuDiagnostic $ui
    } catch { Show-Error $ui 'Falha no diagnóstico GPU' $_ }
    finally { $ui.GpuDiag.Enabled = $true }
}.GetNewClosure()
$ui.GpuDiag.Add_Click($gpuDiagHandler)

$exportHandler = {
    $ui.Export.Enabled = $false
    try {
        $root = Get-TestRoot
        if (-not (Test-Path -LiteralPath $root -PathType Container)) { New-Item -ItemType Directory -Force -Path $root | Out-Null }
        $path = Join-Path $root ('launcher-diagnostic-' + (Get-Date).ToString('yyyyMMdd-HHmmss-fff') + '.txt')
        $ui.Status.Text | Set-Content -LiteralPath $path -Encoding UTF8
        Write-Status $ui "Diagnóstico exportado para: $path"
    } catch { Show-Error $ui 'Falha ao exportar diagnóstico' $_ }
    finally { $ui.Export.Enabled = $true }
}.GetNewClosure()
$ui.Export.Add_Click($exportHandler)

$closeHandler = { $ui.Form.Close() }.GetNewClosure()
$ui.Close.Add_Click($closeHandler)

Write-Status $ui 'Pronto. Selecione os executáveis e use Verificar ou Preparar perfil.'
Write-Status $ui 'Abrir este launcher não inicia o jogo.'
Write-Status $ui "Experimental padrão: $experimentalDefault"

if ($SelfTest) {
    $ui.SelfTestMode = $true
    $ui.SelfTestFailed = $false
    $selfTestHandler = {
        try {
            $ui.Game.Text = $experimentalDefault
            $ui.Original.Text = (Join-Path $repo 'target\release\victory.exe')
            $ui.Experimental.Text = $experimentalDefault
            $ui.ExperimentalBuild.SelectedIndex = 0
            if ($ui.Experimental.Text -ne (Join-Path $repo 'target\release\victory.exe')) { throw 'SELFTEST não selecionou o build Release.' }
            $ui.ExperimentalBuild.SelectedIndex = 1
            if ($ui.Experimental.Text -ne $experimentalDefault) { throw 'SELFTEST não selecionou o build DIAG.' }
            $ui.Export.PerformClick()
            $guardRoot = Get-TestRoot
            $guardB = Join-Path $guardRoot 'B-experimental'
            if (-not (Test-Path -LiteralPath $guardB -PathType Container)) { New-Item -ItemType Directory -Force -Path $guardB | Out-Null }
            $guardPid = Join-Path $guardB 'running.pid'
            Set-Content -LiteralPath $guardPid -Value ([string]$PID) -Encoding ASCII
            try {
                $guardRejected = $false
                try { Assert-NoOtherProfileRunning $guardRoot (Join-Path $guardRoot 'A-original') } catch { $guardRejected = $true }
                if (-not $guardRejected) { throw 'SELFTEST não bloqueou a execução simultânea A/B.' }
            } finally {
                Remove-Item -LiteralPath $guardPid -Force -ErrorAction SilentlyContinue
            }
            if ($SelfTestGpu) {
                $ui.GpuDiag.PerformClick()
                if (-not $ui.LastGpuDiagnosticResult) { throw 'SELFTEST GPU não recebeu resultado do callback.' }
                $device = $ui.LastGpuDiagnosticResult.DeviceResult
                if ($device.Result -ne 'success') {
                    throw ("SELFTEST GPU não aprovado: resultado={0}, exit={1}, disponível={2}. Consulte o manifesto {3}." -f $device.Result, $device.ExitCode, $device.ExitCodeAvailable, $ui.LastGpuDiagnosticResult.Manifest)
                }
                Write-Status $ui 'SELFTEST GPU concluído: config e upscaler-check executados; nenhum jogo iniciado.'
            } else {
                $ui.Verify.PerformClick()
                $ui.Profile.SelectedIndex = 1
                $ui.Prepare.PerformClick()
                $ui.Console.SelectedIndex = 1
                $ui.Resolution.SelectedIndex = 1
                $ui.Prepare.PerformClick()
                if ($ui.Console.SelectedIndex -ne 1 -or $ui.Resolution.SelectedIndex -ne 1) {
                    throw 'SELFTEST não preservou as seleções Series S e 1080to1440.'
                }
                $ui.Profile.SelectedIndex = 0
                $ui.Prepare.PerformClick()
                $ui.Game.Text = Join-Path ([System.IO.Path]::GetTempPath()) 'victory-launcher-no-game.exe'
                $ui.Start.PerformClick()
                if (-not $ui.Start.Enabled) { throw 'SELFTEST Start não reabilitou o botão após erro de validação.' }
                if ([string]::IsNullOrWhiteSpace([string]$ui.LastError)) { throw 'SELFTEST Start não registrou o erro no status.' }
                Write-Status $ui 'SELFTEST aprovado: verificação, callbacks e preparação A/B executados; nenhum jogo iniciado.'
            }
            $ui.Form.Close()
            [System.Windows.Forms.Application]::ExitThread()
        } catch {
            $ui.SelfTestFailed = $true
            Write-Status $ui ("SELFTEST falhou: {0}`r`n{1}" -f $_.Exception.Message, $_.ScriptStackTrace)
            $ui.Form.Close()
            [System.Windows.Forms.Application]::ExitThread()
            Write-Error ("SELFTEST falhou: {0}`r`n{1}" -f $_.Exception.Message, $_.ScriptStackTrace) -ErrorAction Continue
        }
    }.GetNewClosure()
    $form.Add_Shown($selfTestHandler)
}
[void]$form.ShowDialog()
if ($SelfTest) {
    if ($ui.SelfTestFailed) { exit 1 }
    exit 0
}
