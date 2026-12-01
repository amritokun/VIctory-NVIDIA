# Taki-Victory PC Edition Launcher: four pages (Play, Graphics, Keys, My PC). Contains and copies no
# game files: it points to the game folder chosen by the player. Prepares shaders and pipelines with
# a real progress percentage, applies graphics settings and keyboard bindings, then starts the game via
# play-foxhound.ps1. Opened by Launcher-LowEnd.cmd (repo) or Jouer.cmd (PC folder).
param([string]$Exe = '', [switch]$Lines, [string]$Shot = '', [string]$TestKey = '')
Add-Type -AssemblyName PresentationFramework, PresentationCore, WindowsBase, System.Windows.Forms
Add-Type -Namespace Win -Name U -MemberDefinition '[DllImport("user32.dll")] public static extern uint MapVirtualKeyW(uint code, uint type);'
$ErrorActionPreference = 'Stop'
$repo = Split-Path $PSScriptRoot -Parent
$victory = Join-Path $repo 'target\release\victory.exe'
$play = Join-Path $PSScriptRoot 'play-foxhound.ps1'
$ssdScript = Join-Path $PSScriptRoot 'ssd-hot-files.ps1'
$data = Join-Path $env:LOCALAPPDATA 'victory'
$logs = Join-Path $data 'logs'
New-Item -ItemType Directory -Force -Path $logs | Out-Null
# Player settings: inside 'reglages' next to 'moteur' (PC folder), otherwise with the layer's data.
$settingsDir = if ((Split-Path $repo -Leaf) -eq 'moteur') { Join-Path (Split-Path $repo -Parent) 'reglages' } else { $data }
New-Item -ItemType Directory -Force -Path $settingsDir | Out-Null
$stateFile = Join-Path $settingsDir 'lanceur.json'
$keysFile = Join-Path $settingsDir 'touches.txt'
$menuFile = Join-Path $repo 'victory-settings.txt'
$heavy = 'Discord', 'chrome', 'msedge', 'brave', 'opera', 'firefox', 'Spotify', 'steamwebhelper', 'EpicGamesLauncher', 'Teams'
$hot = 'shaders.rpf', 'packs.rpf', 'anim.rpf', 'data\ttdb\props'
# AMD files for FSR 3 frame generation: where `victory get-fsr` places them, otherwise in the layer's folder.
$fsrDirs = (Join-Path $data 'amd-fidelityfx'), (Join-Path $repo 'amd-sdk\FidelityFX\bin')
function Get-FsrDir { $fsrDirs | Where-Object { Test-Path (Join-Path $_ 'amd_fidelityfx_framegeneration_dx12.dll') } | Select-Object -First 1 }

# Graphics presets. res: s720 (Series S profile), x1080 or x1440 (Series X profile).
$presets = [ordered]@{
    min = @{ title = 'Minimum'; text = 'GTX 1660 / 6 GB GPU, 12 GB RAM'; res = 's720'; fps = 15; particles = $false; mirrors = $false; ondemand = $true; dlss = 'performance'; fg = $false }
    low = @{ title = 'Recommended'; text = 'RTX 3060 / 8 to 12 GB GPU, 16 GB RAM'; res = 's720'; fps = 15; particles = $false; mirrors = $true; ondemand = $false; dlss = 'performance'; fg = $false }
    mid = @{ title = 'Quality'; text = '12 GB GPU and 24 GB RAM or more'; res = 'x1080'; fps = 30; particles = $true; mirrors = $true; ondemand = $false; dlss = 'quality'; fg = $false }
}

function Get-State {
    $s = try { Get-Content $stateFile -Raw | ConvertFrom-Json } catch { $null }
    if (-not $s) { $s = try { Get-Content (Join-Path $data 'lanceur.json') -Raw | ConvertFrom-Json } catch { $null } }
    if (-not $s) { $s = [pscustomobject]@{} }
    foreach ($k in 'shaders', 'exe', 'tier', 'shaderCount', 'gfx', 'modmenu') { if (-not ($s.PSObject.Properties.Name -contains $k)) { $s | Add-Member $k '' } }
    $s
}
function Save-State($s) { $s | ConvertTo-Json -Depth 4 | Set-Content $stateFile -Encoding UTF8 }
function Get-BuildId { (Get-FileHash $victory -Algorithm SHA256).Hash.Substring(0, 16) }

# ---- PC hardware
function Get-Pc {
    $os = Get-CimInstance Win32_OperatingSystem
    $gpu = Get-CimInstance Win32_VideoController | Where-Object { $_.Name -match 'NVIDIA|AMD|Radeon|Intel Arc' } | Select-Object -First 1
    $vram = 0
    try {
        Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Control\Class\{4d36e968-e325-11ce-bfc1-08002be10318}' -ErrorAction Stop |
            ForEach-Object { $p = Get-ItemProperty $_.PSPath -ErrorAction SilentlyContinue
                if ($p.'HardwareInformation.qwMemorySize' -and $p.DriverDesc -eq $gpu.Name) { $vram = [math]::Max($vram, [double]$p.'HardwareInformation.qwMemorySize') } }
    } catch {}
    if (-not $vram -and $gpu) { $vram = [double]$gpu.AdapterRAM }
    [pscustomobject]@{
        Gpu = if ($gpu) { $gpu.Name } else { 'unknown GPU' }
        VramGb = [math]::Round($vram / 1GB)
        RamGb = [math]::Round($os.TotalVisibleMemorySize / 1MB)
        Threads = [Environment]::ProcessorCount
        Cpu = (Get-CimInstance Win32_Processor | Select-Object -First 1).Name.Trim()
    }
}
function Get-DriveKind([string]$path) {
    try {
        $letter = ($path -replace '^[\\?]+', '').Substring(0, 1)
        $part = Get-Partition -DriveLetter $letter -ErrorAction Stop
        (Get-PhysicalDisk | Where-Object DeviceId -eq $part.DiskNumber).MediaType
    } catch { 'Unknown' }
}
function Get-SuggestedTier($pc) {
    if ($pc.RamGb -lt 15 -or $pc.VramGb -lt 8) { 'min' } elseif ($pc.VramGb -ge 12 -and $pc.RamGb -ge 24) { 'mid' } else { 'low' }
}

[xml]$xaml = @'
<Window xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation"
        xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
        Title="Taki-Victory — PC Edition" Width="1040" Height="780" WindowStartupLocation="CenterScreen"
        Background="#0E0F11" Foreground="#E9E7E2" FontFamily="Segoe UI" ResizeMode="CanMinimize">
  <Window.Resources>
    <Style TargetType="Button">
      <Setter Property="Foreground" Value="#E9E7E2"/><Setter Property="Background" Value="#1C1E22"/>
      <Setter Property="BorderBrush" Value="#2E3137"/><Setter Property="Padding" Value="14,8"/><Setter Property="FontSize" Value="13"/>
      <Setter Property="Cursor" Value="Hand"/><Setter Property="Margin" Value="0,0,8,0"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="Button">
        <Border x:Name="b" Background="{TemplateBinding Background}" BorderBrush="{TemplateBinding BorderBrush}" BorderThickness="1" CornerRadius="8" Padding="{TemplateBinding Padding}">
          <ContentPresenter HorizontalAlignment="Center" VerticalAlignment="Center"/></Border>
        <ControlTemplate.Triggers>
          <Trigger Property="IsMouseOver" Value="True"><Setter TargetName="b" Property="BorderBrush" Value="#6A6E75"/></Trigger>
          <Trigger Property="IsKeyboardFocused" Value="True"><Setter TargetName="b" Property="BorderBrush" Value="#E8A33D"/></Trigger>
          <Trigger Property="IsEnabled" Value="False"><Setter TargetName="b" Property="Opacity" Value="0.45"/></Trigger>
        </ControlTemplate.Triggers></ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="Nav" TargetType="RadioButton">
      <Setter Property="Foreground" Value="#9A9790"/><Setter Property="FontSize" Value="14"/><Setter Property="Cursor" Value="Hand"/><Setter Property="Margin" Value="0,0,0,4"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="RadioButton">
        <Border x:Name="b" Background="Transparent" CornerRadius="8" Padding="14,9" BorderThickness="1" BorderBrush="Transparent">
          <ContentPresenter/></Border>
        <ControlTemplate.Triggers>
          <Trigger Property="IsMouseOver" Value="True"><Setter Property="Foreground" Value="#E9E7E2"/></Trigger>
          <Trigger Property="IsKeyboardFocused" Value="True"><Setter TargetName="b" Property="BorderBrush" Value="#E8A33D"/></Trigger>
          <Trigger Property="IsChecked" Value="True"><Setter TargetName="b" Property="Background" Value="#1C1E22"/><Setter TargetName="b" Property="BorderBrush" Value="#2E3137"/><Setter Property="Foreground" Value="#E9E7E2"/></Trigger>
        </ControlTemplate.Triggers></ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style TargetType="RadioButton"><Setter Property="Foreground" Value="#E9E7E2"/><Setter Property="FontSize" Value="13"/><Setter Property="Margin" Value="0,0,24,8"/></Style>
    <Style TargetType="CheckBox"><Setter Property="Foreground" Value="#E9E7E2"/><Setter Property="FontSize" Value="13"/><Setter Property="Margin" Value="0,0,0,10"/></Style>
    <Style x:Key="Card" TargetType="Border"><Setter Property="Background" Value="#15171A"/><Setter Property="BorderBrush" Value="#24272C"/>
      <Setter Property="BorderThickness" Value="1"/><Setter Property="CornerRadius" Value="12"/><Setter Property="Padding" Value="20,16"/><Setter Property="Margin" Value="0,0,0,12"/></Style>
    <Style TargetType="ScrollBar">
      <Setter Property="Width" Value="8"/><Setter Property="MinWidth" Value="8"/><Setter Property="Background" Value="Transparent"/>
      <Setter Property="Template"><Setter.Value><ControlTemplate TargetType="ScrollBar">
        <Grid Background="Transparent"><Track x:Name="PART_Track" IsDirectionReversed="True"><Track.Thumb><Thumb>
          <Thumb.Template><ControlTemplate TargetType="Thumb"><Border Background="#3A3D43" CornerRadius="4"/></ControlTemplate></Thumb.Template>
        </Thumb></Track.Thumb></Track></Grid></ControlTemplate></Setter.Value></Setter>
    </Style>
    <Style x:Key="H" TargetType="TextBlock"><Setter Property="FontSize" Value="24"/><Setter Property="FontWeight" Value="SemiBold"/><Setter Property="Margin" Value="0,0,0,4"/></Style>
    <Style x:Key="Sub" TargetType="TextBlock"><Setter Property="FontSize" Value="13"/><Setter Property="Foreground" Value="#9A9790"/><Setter Property="TextWrapping" Value="Wrap"/><Setter Property="Margin" Value="0,0,0,16"/></Style>
    <Style x:Key="L" TargetType="TextBlock"><Setter Property="FontSize" Value="13"/><Setter Property="FontWeight" Value="SemiBold"/><Setter Property="Margin" Value="0,0,0,8"/></Style>
  </Window.Resources>
  <Grid Background="#0E0F11">
    <Grid.ColumnDefinitions><ColumnDefinition Width="216"/><ColumnDefinition Width="*"/></Grid.ColumnDefinitions>
    <Border Background="#121316" BorderBrush="#24272C" BorderThickness="0,0,1,0">
      <DockPanel Margin="16,24,16,18">
        <StackPanel DockPanel.Dock="Top" Margin="8,0,0,24">
          <TextBlock FontSize="22" FontWeight="SemiBold"><Run Foreground="#E8A33D" Text="Taki-"/><Run Text="Victory"/></TextBlock>
          <TextBlock Text="PC Edition" Foreground="#9A9790" FontSize="12" Margin="0,2,0,0"/>
        </StackPanel>
        <TextBlock x:Name="Build" DockPanel.Dock="Bottom" Foreground="#6E6B66" FontSize="11" Margin="8,0,0,0" TextWrapping="Wrap"/>
        <StackPanel>
          <RadioButton x:Name="NavPlay" Style="{StaticResource Nav}" GroupName="nav" Content="Play" IsChecked="True"/>
          <RadioButton x:Name="NavGfx" Style="{StaticResource Nav}" GroupName="nav" Content="Graphics"/>
          <RadioButton x:Name="NavKeys" Style="{StaticResource Nav}" GroupName="nav" Content="Keys"/>
          <RadioButton x:Name="NavPc" Style="{StaticResource Nav}" GroupName="nav" Content="My PC"/>
        </StackPanel>
      </DockPanel>
    </Border>
    <Grid Grid.Column="1" Margin="32,26,32,22">
      <Grid.RowDefinitions><RowDefinition Height="*"/><RowDefinition Height="Auto"/></Grid.RowDefinitions>

      <Grid x:Name="PagePlay">
        <Grid.RowDefinitions><RowDefinition Height="Auto"/><RowDefinition Height="Auto"/><RowDefinition Height="*"/></Grid.RowDefinitions>
        <StackPanel>
          <TextBlock Text="Play" Style="{StaticResource H}"/>
          <TextBlock x:Name="PlaySub" Style="{StaticResource Sub}"/>
        </StackPanel>
        <Border Grid.Row="1" Style="{StaticResource Card}">
          <StackPanel>
            <TextBlock x:Name="PlayPreset" FontSize="15" FontWeight="SemiBold"/>
            <TextBlock x:Name="PlayDetail" Foreground="#9A9790" FontSize="12" TextWrapping="Wrap" Margin="0,4,0,0"/>
            <TextBlock x:Name="PlayWarn" Foreground="#E8A33D" FontSize="12" TextWrapping="Wrap" Margin="0,8,0,0" Visibility="Collapsed"/>
            <CheckBox x:Name="ModMenu" Content="Experimental free-fly (F6 still, F7 after moving, F8 toggle fly, F9 reset)" Margin="0,12,0,0" Foreground="#9A9790" FontSize="12"/>
          </StackPanel>
        </Border>
        <Border Grid.Row="2" Style="{StaticResource Card}">
          <DockPanel>
            <TextBlock DockPanel.Dock="Top" Text="Log" Style="{StaticResource L}"/>
            <TextBox x:Name="Log" Background="#15171A" Foreground="#9A9790" BorderThickness="0" FontFamily="Consolas" FontSize="12"
                     IsReadOnly="True" TextWrapping="Wrap" VerticalScrollBarVisibility="Auto"/>
          </DockPanel>
        </Border>
      </Grid>

      <ScrollViewer x:Name="PageGfx" Visibility="Collapsed" VerticalScrollBarVisibility="Auto">
        <StackPanel>
          <TextBlock Text="Graphics" Style="{StaticResource H}"/>
          <TextBlock Style="{StaticResource Sub}" Text="Pick a preset, or customize individual settings. Applied on next launch."/>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Preset" Style="{StaticResource L}"/>
              <StackPanel x:Name="Presets"/>
              <TextBlock x:Name="Custom" Text="Custom settings" Foreground="#E8A33D" FontSize="12" Visibility="Collapsed"/>
            </StackPanel>
          </Border>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Resolution" Style="{StaticResource L}"/>
              <WrapPanel>
                <RadioButton x:Name="ResS" GroupName="res" Content="1280 × 720 (fastest)"/>
                <RadioButton x:Name="ResX1080" GroupName="res" Content="1920 × 1080"/>
                <RadioButton x:Name="ResX1440" GroupName="res" Content="2560 × 1440"/>
              </WrapPanel>
              <TextBlock Text="Frame rate limit" Style="{StaticResource L}" Margin="0,8,0,8"/>
              <WrapPanel>
                <RadioButton x:Name="Fps15" GroupName="fps" Content="15 (steady, recommended on mid-range PCs)"/>
                <RadioButton x:Name="Fps30" GroupName="fps" Content="30 (title target)"/>
                <RadioButton x:Name="Fps60" GroupName="fps" Content="60"/>
                <RadioButton x:Name="FpsFree" GroupName="fps" Content="Unlimited"/>
              </WrapPanel>
            </StackPanel>
          </Border>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="DLSS upscaling (RTX GPUs)" Style="{StaticResource L}"/>
              <WrapPanel>
                <RadioButton x:Name="DlssOff" GroupName="dlss" Content="Off"/>
                <RadioButton x:Name="DlssPerf" GroupName="dlss" Content="Performance (fastest)"/>
                <RadioButton x:Name="DlssBal" GroupName="dlss" Content="Balanced"/>
                <RadioButton x:Name="DlssQual" GroupName="dlss" Content="Quality"/>
              </WrapPanel>
              <CheckBox x:Name="FrameGen" Content="FSR 3 Frame Generation (requires DLSS; not recommended: can fill VRAM in the city)" Margin="0,6,0,6"/>
              <TextBlock x:Name="UpNote" Foreground="#9A9790" FontSize="12" TextWrapping="Wrap"/>
              <Button x:Name="GetFsr" Content="Download AMD files (30 MB)" HorizontalAlignment="Left" Margin="0,8,0,0" Visibility="Collapsed"/>
            </StackPanel>
          </Border>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Details" Style="{StaticResource L}"/>
              <CheckBox x:Name="Particles" Content="Particles (smoke, sparks, splashes)"/>
              <CheckBox x:Name="Mirrors" Content="Mirror reflections"/>
              <CheckBox x:Name="OnDemand" Content="Stream textures on demand (less VRAM, details load later)"/>
              <CheckBox x:Name="Tex512" Content="Cap textures at 512 × 512 (much less VRAM &amp; copies, blurrier up close)"/>
              <CheckBox x:Name="Fullscreen" Content="Borderless fullscreen" Margin="0"/>
            </StackPanel>
          </Border>
        </StackPanel>
      </ScrollViewer>

      <Grid x:Name="PageKeys" Visibility="Collapsed">
        <Grid.RowDefinitions><RowDefinition Height="Auto"/><RowDefinition Height="*"/><RowDefinition Height="Auto"/></Grid.RowDefinitions>
        <StackPanel>
          <TextBlock Text="Keys" Style="{StaticResource H}"/>
          <TextBlock Style="{StaticResource Sub}" Text="The game expects a controller: each keyboard key maps to a gamepad button. Click a key, then press the key you want. A plugged-in controller works simultaneously."/>
        </StackPanel>
        <Border Grid.Row="1" Style="{StaticResource Card}" Padding="20,8">
          <ScrollViewer VerticalScrollBarVisibility="Auto"><StackPanel x:Name="Keys" Margin="0,0,12,0"/></ScrollViewer>
        </Border>
        <DockPanel Grid.Row="2" LastChildFill="False" Margin="0,0,0,12">
          <Button x:Name="KeysReset" Content="Restore default keys"/>
          <TextBlock x:Name="KeysNote" Foreground="#9A9790" FontSize="12" VerticalAlignment="Center" Margin="8,0,0,0"/>
        </DockPanel>
      </Grid>

      <ScrollViewer x:Name="PagePc" Visibility="Collapsed" VerticalScrollBarVisibility="Auto">
        <StackPanel>
          <TextBlock Text="My PC" Style="{StaticResource H}"/>
          <TextBlock x:Name="PcSub" Style="{StaticResource Sub}"/>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Checks" Style="{StaticResource L}"/>
              <StackPanel x:Name="Checks"/>
              <WrapPanel Margin="0,8,0,0">
                <Button x:Name="FixPage" Content="Move pagefile to SSD" Visibility="Collapsed"/>
                <Button x:Name="FixSsd" Content="Move hot game files to SSD" Visibility="Collapsed"/>
                <Button x:Name="CloseApps" Content="Close these programs" Visibility="Collapsed"/>
              </WrapPanel>
            </StackPanel>
          </Border>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Game folder" Style="{StaticResource L}"/>
              <TextBlock x:Name="GamePath" Foreground="#9A9790" FontSize="12" TextWrapping="Wrap" Margin="0,0,0,10"/>
              <WrapPanel>
                <Button x:Name="PickGame" Content="Choose game folder"/>
                <Button x:Name="Summary" Content="Recent runs summary"/>
              </WrapPanel>
            </StackPanel>
          </Border>
        </StackPanel>
      </ScrollViewer>

      <Grid Grid.Row="1" Margin="0,6,0,0">
        <Grid.ColumnDefinitions><ColumnDefinition Width="*"/><ColumnDefinition Width="Auto"/><ColumnDefinition Width="Auto"/></Grid.ColumnDefinitions>
        <StackPanel VerticalAlignment="Center" Margin="0,0,20,0">
          <DockPanel>
            <TextBlock x:Name="Pct" DockPanel.Dock="Right" FontSize="13" FontWeight="SemiBold" Foreground="#E8A33D"/>
            <TextBlock x:Name="Step" Text="Ready" FontSize="13" FontWeight="SemiBold" TextTrimming="CharacterEllipsis"/>
          </DockPanel>
          <ProgressBar x:Name="Bar" Height="6" Margin="0,8,0,0" Minimum="0" Maximum="100" Background="#24272C" Foreground="#E8A33D" BorderThickness="0"/>
        </StackPanel>
        <Button x:Name="Prep" Grid.Column="1" Content="Prepare only" VerticalAlignment="Center"/>
        <Button x:Name="Go" Grid.Column="2" Content="PLAY" Background="#E9E7E2" Foreground="#0E0F11" BorderBrush="#E9E7E2" FontWeight="SemiBold" FontSize="15" Padding="44,12" Margin="0"/>
      </Grid>
    </Grid>
  </Grid>
</Window>
'@
$win = [Windows.Markup.XamlReader]::Load((New-Object System.Xml.XmlNodeReader $xaml))
$ui = @{}
foreach ($n in 'Build', 'NavPlay', 'NavGfx', 'NavKeys', 'NavPc', 'PagePlay', 'PageGfx', 'PageKeys', 'PagePc', 'PlaySub', 'PlayPreset', 'PlayDetail', 'PlayWarn', 'ModMenu', 'Log',
    'Presets', 'Custom', 'ResS', 'ResX1080', 'ResX1440', 'Fps15', 'Fps30', 'Fps60', 'FpsFree', 'Particles', 'Mirrors', 'OnDemand', 'Tex512', 'Fullscreen', 'DlssOff', 'DlssPerf', 'DlssBal', 'DlssQual', 'FrameGen', 'UpNote', 'GetFsr', 'Keys', 'KeysReset', 'KeysNote',
    'PcSub', 'Checks', 'FixPage', 'FixSsd', 'CloseApps', 'GamePath', 'PickGame', 'Summary', 'Pct', 'Step', 'Bar', 'Prep', 'Go') { $ui[$n] = $win.FindName($n) }

function Add-Log([string]$t) { $ui.Log.AppendText(('[{0:HH:mm:ss}] {1}' -f (Get-Date), $t) + "`r`n"); $ui.Log.ScrollToEnd() }
function Set-Progress([double]$v, [string]$label) { $ui.Bar.Value = [math]::Min(100, [math]::Max(0, $v)); $ui.Pct.Text = if ($label) { $label } else { '{0:N0}%' -f $ui.Bar.Value } }

# ---- pages
$pages = [ordered]@{ NavPlay = 'PagePlay'; NavGfx = 'PageGfx'; NavKeys = 'PageKeys'; NavPc = 'PagePc' }
function Show-Page([string]$nav) {
    foreach ($k in $pages.Keys) { $ui[$pages[$k]].Visibility = if ($k -eq $nav) { 'Visible' } else { 'Collapsed' } }
    if (-not $ui[$nav].IsChecked) { $ui[$nav].IsChecked = $true }
    Stop-Capture
    if ($nav -eq 'NavPlay') { Show-Play } elseif ($nav -eq 'NavPc') { Show-Checks }
}
foreach ($k in $pages.Keys) { $ui[$k].Tag = $k; $ui[$k].Add_Checked({ Show-Page $this.Tag }) }

# ---- game folder
$state = Get-State
if (-not $Exe) { $Exe = if ($state.exe -and (Test-Path $state.exe)) { $state.exe } else { 'D:\Games\GTA5\game_scarlett_master.exe' } }
function Select-Game {
    $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
    $dlg.Description = 'Select your game folder (the folder containing game_scarlett_master.exe)'
    if ($dlg.ShowDialog() -eq 'OK') {
        $candidate = Join-Path $dlg.SelectedPath 'game_scarlett_master.exe'
        if (Test-Path $candidate) { $script:Exe = $candidate; $s = Get-State; $s.exe = $candidate; Save-State $s; return $true }
        [Windows.MessageBox]::Show('No game_scarlett_master.exe found in that folder.') | Out-Null
    }
    $false
}

# ---- graphics
$script:applying = $false
$suggested = Get-SuggestedTier ($script:pc = Get-Pc)
# DLSS only works on RTX cards; the layer's FSR 3 frame generation requires DLSS.
$script:rtx = $script:pc.Gpu -match 'RTX'
function Update-Upscale {
    foreach ($n in 'DlssOff', 'DlssPerf', 'DlssBal', 'DlssQual', 'FrameGen') { $ui[$n].IsEnabled = $script:rtx }
    $missing = $script:rtx -and -not (Get-FsrDir)
    $ui.GetFsr.Visibility = if ($missing) { 'Visible' } else { 'Collapsed' }
    $ui.UpNote.Text = if (-not $script:rtx) { 'Your GPU is not an RTX card: DLSS and the layer''s frame generation are unavailable.' }
        elseif ($missing) { 'Frame generation requires two AMD files, downloaded from AMD''s GitHub.' }
        else { 'Measured on RTX 3060 + Ryzen 5 3600: 9 fps without DLSS, 11 fps with DLSS Performance.' }
}
function Set-Gfx($g) {
    $script:applying = $true
    $ui.ResS.IsChecked = $g.res -eq 's720'; $ui.ResX1080.IsChecked = $g.res -eq 'x1080'; $ui.ResX1440.IsChecked = $g.res -eq 'x1440'
    $ui.Fps15.IsChecked = [int]$g.fps -eq 15; $ui.Fps30.IsChecked = [int]$g.fps -eq 30; $ui.Fps60.IsChecked = [int]$g.fps -eq 60; $ui.FpsFree.IsChecked = [int]$g.fps -ge 1000
    $ui.Particles.IsChecked = [bool]$g.particles; $ui.Mirrors.IsChecked = [bool]$g.mirrors; $ui.OnDemand.IsChecked = [bool]$g.ondemand; $ui.Tex512.IsChecked = [bool]$g.tex512
    $d = if ($script:rtx -and $g.dlss) { [string]$g.dlss } else { 'off' }
    $ui.DlssOff.IsChecked = $d -eq 'off'; $ui.DlssPerf.IsChecked = $d -eq 'performance'; $ui.DlssBal.IsChecked = $d -eq 'balanced'; $ui.DlssQual.IsChecked = $d -eq 'quality'
    $ui.FrameGen.IsChecked = $d -ne 'off' -and [bool]$g.fg
    $script:applying = $false
}
function Get-Gfx {
    @{
        res = if ($ui.ResX1440.IsChecked) { 'x1440' } elseif ($ui.ResX1080.IsChecked) { 'x1080' } else { 's720' }
        fps = if ($ui.FpsFree.IsChecked) { 1000 } elseif ($ui.Fps60.IsChecked) { 60 } elseif ($ui.Fps15.IsChecked) { 15 } else { 30 }
        particles = [bool]$ui.Particles.IsChecked; mirrors = [bool]$ui.Mirrors.IsChecked; ondemand = [bool]$ui.OnDemand.IsChecked; tex512 = [bool]$ui.Tex512.IsChecked
        dlss = if ($ui.DlssPerf.IsChecked) { 'performance' } elseif ($ui.DlssBal.IsChecked) { 'balanced' } elseif ($ui.DlssQual.IsChecked) { 'quality' } else { 'off' }
        fg = [bool]$ui.FrameGen.IsChecked
    }
}
function Get-PresetOf($g) {
    foreach ($k in $presets.Keys) {
        $p = $presets[$k]
        if ($p.res -eq $g.res -and $p.fps -eq $g.fps -and $p.particles -eq $g.particles -and $p.mirrors -eq $g.mirrors -and $p.ondemand -eq $g.ondemand -and (-not $script:rtx -or ($p.dlss -eq $g.dlss -and $p.fg -eq $g.fg))) { return $k }
    }
    'custom'
}
function Save-Gfx {
    $g = Get-Gfx; $tier = Get-PresetOf $g
    $script:applying = $true
    foreach ($rb in $ui.Presets.Children) { $rb.IsChecked = ($rb.Tag -eq $tier) }
    $script:applying = $false
    $ui.Custom.Visibility = if ($tier -eq 'custom') { 'Visible' } else { 'Collapsed' }
    $s = Get-State; $s.tier = $tier; $s.gfx = [pscustomobject]$g; Save-State $s
}
foreach ($k in $presets.Keys) {
    $rb = New-Object Windows.Controls.RadioButton
    $rb.GroupName = 'preset'; $rb.Tag = $k; $rb.Margin = '0,0,0,10'
    $sp = New-Object Windows.Controls.StackPanel
    $t1 = New-Object Windows.Controls.TextBlock; $t1.FontSize = 14; $t1.FontWeight = 'SemiBold'
    $t1.Text = $presets[$k].title + $(if ($k -eq $suggested) { '   (recommended for your PC)' } else { '' })
    $t2 = New-Object Windows.Controls.TextBlock; $t2.FontSize = 12; $t2.Foreground = '#9A9790'; $t2.Text = $presets[$k].text
    [void]$sp.Children.Add($t1); [void]$sp.Children.Add($t2); $rb.Content = $sp
    $rb.Add_Checked({ if (-not $script:applying) { Set-Gfx $presets[$this.Tag]; Save-Gfx } })
    [void]$ui.Presets.Children.Add($rb)
}
$first = if ($state.gfx -and $state.gfx.res) { $state.gfx } elseif ($state.tier -and $presets.Contains([string]$state.tier)) { $presets[[string]$state.tier] } else { $presets[$suggested] }
Set-Gfx $first
foreach ($n in 'ResS', 'ResX1080', 'ResX1440', 'Fps15', 'Fps30', 'Fps60', 'FpsFree') { $ui[$n].Add_Checked({ if (-not $script:applying) { Save-Gfx } }) }
foreach ($n in 'Particles', 'Mirrors', 'OnDemand', 'Tex512') { $ui[$n].Add_Click({ Save-Gfx }) }
foreach ($n in 'DlssPerf', 'DlssBal', 'DlssQual') { $ui[$n].Add_Checked({ if (-not $script:applying) { Save-Gfx } }) }
$ui.DlssOff.Add_Checked({ if (-not $script:applying) { $ui.FrameGen.IsChecked = $false; Save-Gfx } })
$ui.FrameGen.Add_Click({ if ($ui.FrameGen.IsChecked -and $ui.DlssOff.IsChecked) { $script:applying = $true; $ui.DlssPerf.IsChecked = $true; $script:applying = $false }; Save-Gfx })
$ui.GetFsr.Add_Click({
    $ui.GetFsr.IsEnabled = $false; $ui.UpNote.Text = 'Downloading…'
    $win.Dispatcher.Invoke([action]{}, [Windows.Threading.DispatcherPriority]::Render)
    Start-Process -FilePath $victory -ArgumentList 'get-fsr' -WorkingDirectory $repo -WindowStyle Hidden -Wait
    $ui.GetFsr.IsEnabled = $true; Update-Upscale
    if (-not (Get-FsrDir)) { $ui.UpNote.Text = 'Download failed: check your internet connection and try again.' }
})
Update-Upscale
# Fullscreen: shared with the F1 menu (victory-settings.txt), read and written here so there is one setting.
function Get-MenuLines { if (Test-Path $menuFile) { @(Get-Content $menuFile) } else { @() } }
$ui.Fullscreen.IsChecked = [bool](Get-MenuLines | Where-Object { $_ -match '^\s*VICTORY_FULLSCREEN\s*=\s*1\s*$' })
$ui.Fullscreen.Add_Click({
    $lines = @(Get-MenuLines | Where-Object { $_ -notmatch '^\s*VICTORY_FULLSCREEN\s*=' })
    if ($ui.Fullscreen.IsChecked) { $lines += 'VICTORY_FULLSCREEN=1' }
    Set-Content $menuFile $lines -Encoding ASCII
})
Save-Gfx

$ui.ModMenu.IsChecked = [bool]$state.modmenu
$ui.ModMenu.Add_Click({ $s = Get-State; $s.modmenu = [bool]$ui.ModMenu.IsChecked; Save-State $s })

# ---- keys: each line of touches.txt is "gamepad part = virtual key" (VICTORY_KEYMAP)
$actions = @(
    @{ id = 'move_up'; label = 'Move forward'; pad = 'left stick'; scan = 0x11 }
    @{ id = 'move_down'; label = 'Move backward'; pad = 'left stick'; scan = 0x1F }
    @{ id = 'move_left'; label = 'Move left'; pad = 'left stick'; scan = 0x1E }
    @{ id = 'move_right'; label = 'Move right'; pad = 'left stick'; scan = 0x20 }
    @{ id = 'look_up'; label = 'Look up'; pad = 'right stick'; scan = 0x17 }
    @{ id = 'look_down'; label = 'Look down'; pad = 'right stick'; scan = 0x25 }
    @{ id = 'look_left'; label = 'Look left'; pad = 'right stick'; scan = 0x24 }
    @{ id = 'look_right'; label = 'Look right'; pad = 'right stick'; scan = 0x26 }
    @{ id = 'a'; label = 'A button'; pad = 'confirm'; vk = 13 }
    @{ id = 'b'; label = 'B button'; pad = 'back'; vk = 8 }
    @{ id = 'x'; label = 'X button'; pad = ''; scan = 0x2D }
    @{ id = 'y'; label = 'Y button'; pad = ''; scan = 0x15 }
    @{ id = 'lt'; label = 'Left trigger'; pad = 'LT'; scan = 0x2C }
    @{ id = 'rt'; label = 'Right trigger'; pad = 'RT'; scan = 0x2E }
    @{ id = 'lb'; label = 'Left bumper'; pad = 'LB'; scan = 0x10 }
    @{ id = 'rb'; label = 'Right bumper'; pad = 'RB'; scan = 0x12 }
    @{ id = 'ls'; label = 'Left stick click'; pad = 'L3'; scan = 0x21 }
    @{ id = 'rs'; label = 'Right stick click'; pad = 'R3'; scan = 0x23 }
    @{ id = 'up'; label = 'D-pad: up'; pad = ''; vk = 38 }
    @{ id = 'down'; label = 'D-pad: down'; pad = ''; vk = 40 }
    @{ id = 'left'; label = 'D-pad: left'; pad = ''; vk = 37 }
    @{ id = 'right'; label = 'D-pad: right'; pad = ''; vk = 39 }
    @{ id = 'menu'; label = 'Menu (pause)'; pad = ''; vk = 27 }
    @{ id = 'view'; label = 'View'; pad = ''; vk = 9 }
)
$keyNames = @{ 8 = 'Backspace'; 9 = 'Tab'; 13 = 'Enter'; 20 = 'Caps Lock'; 27 = 'Esc'; 32 = 'Space'; 33 = 'Page Up'; 34 = 'Page Down'; 35 = 'End'; 36 = 'Home'
    37 = 'Left Arrow'; 38 = 'Up Arrow'; 39 = 'Right Arrow'; 40 = 'Down Arrow'; 45 = 'Insert'; 46 = 'Delete'
    160 = 'Left Shift'; 161 = 'Right Shift'; 162 = 'Left Ctrl'; 163 = 'Right Ctrl'; 164 = 'Left Alt'; 165 = 'Right Alt' }
function Get-KeyName([int]$vk) {
    if ($vk -le 0) { return '—' }
    if ($keyNames.ContainsKey($vk)) { return $keyNames[$vk] }
    if ($vk -ge 96 -and $vk -le 105) { return 'Numpad ' + ($vk - 96) }
    if ($vk -ge 112 -and $vk -le 135) { return 'F' + ($vk - 111) }
    $c = [Win.U]::MapVirtualKeyW([uint32]$vk, 2) -band 0x7FFF
    if ($c -gt 32) { return ([string][char]$c).ToUpper() }
    "Key $vk"
}
# The layer's default keys are defined by keyboard position: here, what this layout prints there.
function Get-DefaultKeys {
    $m = @{}
    foreach ($a in $actions) { $m[$a.id] = if ($a.ContainsKey('vk')) { [int]$a.vk } else { [int][Win.U]::MapVirtualKeyW([uint32]$a.scan, 1) } }
    $m
}
function Read-Keys {
    $m = Get-DefaultKeys
    if (-not (Test-Path $keysFile)) { return $m }
    foreach ($a in $actions) { $m[$a.id] = 0 }
    foreach ($l in Get-Content $keysFile) {
        if ($l -match '^\s*(\w+)\s*=\s*(\d+)') { if ($m.ContainsKey($Matches[1])) { $m[$Matches[1]] = [int]$Matches[2] } }
    }
    $m
}
function Save-Keys {
    $lines = @('# Keyboard bindings for the stand-in gamepad, written by the launcher: part = Windows virtual key code')
    foreach ($a in $actions) { if ($script:keys[$a.id] -gt 0) { $lines += ('{0} = {1}' -f $a.id, $script:keys[$a.id]) } }
    Set-Content $keysFile $lines -Encoding ASCII
}
$script:keys = Read-Keys
$script:capture = $null
$script:keyButtons = @{}
function Update-Keys {
    foreach ($a in $actions) { $script:keyButtons[$a.id].Content = Get-KeyName $script:keys[$a.id]; $script:keyButtons[$a.id].BorderBrush = '#2E3137' }
    $ui.KeysNote.Text = if (Test-Path $keysFile) { 'Custom keys' } else { 'Default keys' }
}
function Stop-Capture { if ($script:capture) { $script:capture = $null; Update-Keys } }
foreach ($a in $actions) {
    $row = New-Object Windows.Controls.Grid; $row.Margin = '0,6,0,6'
    foreach ($w in '*', '190') { $cd = New-Object Windows.Controls.ColumnDefinition; $cd.Width = $w; [void]$row.ColumnDefinitions.Add($cd) }
    $tb = New-Object Windows.Controls.TextBlock; $tb.FontSize = 13; $tb.VerticalAlignment = 'Center'
    $tb.Inlines.Add((New-Object Windows.Documents.Run $a.label))
    if ($a.pad) { $r = New-Object Windows.Documents.Run ('   ' + $a.pad); $r.Foreground = '#6E6B66'; $tb.Inlines.Add($r) }
    $b = New-Object Windows.Controls.Button; $b.Tag = $a.id; $b.Margin = '0'; $b.Padding = '10,6'; $b.Focusable = $false
    [Windows.Controls.Grid]::SetColumn($b, 1)
    $b.Add_Click({
        if ($script:capture -eq $this.Tag) { Stop-Capture; return }
        Stop-Capture; $script:capture = $this.Tag; $this.Content = 'Press a key…'; $this.BorderBrush = '#E8A33D'
    })
    [void]$row.Children.Add($tb); [void]$row.Children.Add($b); [void]$ui.Keys.Children.Add($row)
    $script:keyButtons[$a.id] = $b
}
$win.Add_PreviewKeyDown({
    param($from, $e)
    if (-not $script:capture) { return }
    $e.Handled = $true
    $key = if ($e.Key -eq 'System') { $e.SystemKey } else { $e.Key }
    $vk = [Windows.Input.KeyInterop]::VirtualKeyFromKey($key)
    # F1 and F3 are the layer's menus; Windows keys leave the game.
    if ($vk -lt 8 -or $vk -in 112, 114, 91, 92) { $ui.KeysNote.Text = 'That key is reserved, pick another one'; return }
    foreach ($a in $actions) { if ($a.id -ne $script:capture -and $script:keys[$a.id] -eq $vk) { $script:keys[$a.id] = 0 } }
    $script:keys[$script:capture] = $vk; $script:capture = $null
    Save-Keys; Update-Keys
    $empty = @($actions | Where-Object { $script:keys[$_.id] -le 0 })
    if ($empty) { $ui.KeysNote.Text = 'Unbound: ' + (($empty | ForEach-Object { $_.label }) -join ', ') }
})
$ui.KeysReset.Add_Click({ Stop-Capture; Remove-Item $keysFile -ErrorAction SilentlyContinue; $script:keys = Read-Keys; Update-Keys })
Update-Keys

# ---- checks
function Get-MirrorPlan {
    if (-not (Test-Path $Exe) -or (Get-DriveKind $Exe) -eq 'SSD') { return $null }
    $sys = $env:SystemDrive
    if ((Get-DriveKind "$sys\") -ne 'SSD' -or $sys.Substring(0, 1) -eq (Split-Path $Exe).Substring(0, 1)) { return $null }
    $dir = "$sys\VIctorySSD\miroir"
    # Space already used by the mirror counts as available for it (otherwise it throttles itself as it grows);
    # 12 GB always remain free for Windows.
    $held = 0
    if (Test-Path $dir) {
        if (-not ('Win.Sparse' -as [type])) {
            Add-Type -Namespace Win -Name Sparse -MemberDefinition '[DllImport("kernel32.dll", CharSet = CharSet.Unicode)] public static extern uint GetCompressedFileSizeW(string path, out uint high);'
        }
        foreach ($f in Get-ChildItem $dir -File -Recurse -Force -ErrorAction SilentlyContinue) {
            $high = [uint32]0; $low = [Win.Sparse]::GetCompressedFileSizeW($f.FullName, [ref]$high)
            if ($low -ne [uint32]::MaxValue) { $held += [double]$high * 4294967296 + $low }
        }
    }
    $gb = [int][math]::Min(32, [math]::Floor(((Get-PSDrive $sys.Substring(0, 1)).Free + $held) / 1GB - 12))
    if ($gb -lt 4 -and -not (Test-Path $dir)) { return $null }
    [pscustomobject]@{ dir = $dir; gb = [math]::Max(4, $gb); started = (Test-Path $dir) }
}
$script:problems = 0
function Show-Checks {
    $ui.Checks.Children.Clear(); $script:problems = 0
    $line = {
        param($ok, $text)
        if (-not $ok) { $script:problems++ }
        $tb = New-Object Windows.Controls.TextBlock
        $tb.FontSize = 13; $tb.Margin = '0,0,0,6'; $tb.TextWrapping = 'Wrap'
        $mark = New-Object Windows.Documents.Run (@('!   ', 'OK  ')[[int][bool]$ok])
        $mark.Foreground = if ($ok) { '#6CC28E' } else { '#E8A33D' }; $mark.FontWeight = 'SemiBold'
        $tb.Inlines.Add($mark); $tb.Inlines.Add((New-Object Windows.Documents.Run $text))
        [void]$ui.Checks.Children.Add($tb)
    }
    $pc = $script:pc
    $ui.PcSub.Text = '{0} ({1} GB)  ·  {2}  ·  {3} GB RAM' -f $pc.Gpu, $pc.VramGb, $pc.Cpu, $pc.RamGb
    $free = (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB
    & $line ($pc.RamGb -ge 12) ('Memory: {0} GB ({1:N1} GB free){2}' -f $pc.RamGb, $free, $(if ($pc.RamGb -lt 12) { ' — below 12 GB minimum' } else { '' }))
    $gameOk = Test-Path $Exe
    $ui.GamePath.Text = if ($gameOk) { Split-Path $Exe } else { "Not found: $Exe" }
    & $line $gameOk ($(if ($gameOk) { 'Game found' } else { 'Game not found: choose its folder below' }))
    if ($gameOk) {
        $links = @($hot | Where-Object { (Get-Item (Join-Path (Split-Path $Exe) $_) -Force -ErrorAction SilentlyContinue).LinkType })
        if ((Get-DriveKind $Exe) -eq 'SSD') { & $line $true 'Game on SSD'; $ui.FixSsd.Visibility = 'Collapsed' }
        else {
            & $line ($links.Count -eq $hot.Count) ('Game on HDD: most-read files linked to SSD, {0} of {1}' -f $links.Count, $hot.Count)
            $ui.FixSsd.Visibility = if ($links.Count -lt $hot.Count) { 'Visible' } else { 'Collapsed' }
        }
    }
    $mirror = Get-MirrorPlan
    if ($mirror) { & $line $true ($(if ($mirror.started) { 'SSD mirror: previously visited areas load from SSD' } else { 'SSD mirror: ready (first visit loads from HDD, subsequent loads from SSD)' })) }
    $pf = @(Get-CimInstance Win32_PageFileUsage | ForEach-Object Name)
    $pfHdd = @($pf | Where-Object { (Get-DriveKind $_) -ne 'SSD' })
    # With 16 GB RAM or less, it needs 24 GB upfront: Windows doesn't grow it fast enough during loading.
    $pfMb = [int]((Get-CimInstance Win32_PageFileUsage | Measure-Object AllocatedBaseSize -Sum).Sum)
    $pfSmall = $pc.RamGb -le 16 -and $pfMb -lt 24000
    $pfText = "Pagefile: " + ($pf -join ', ') + (' ({0:N0} GB)' -f ($pfMb / 1024)) +
        $(if ($pfHdd) { ' on an HDD: the PC will freeze when RAM fills up' } elseif ($pfSmall) { ' — too small, the game may run out of memory and crash' } else { ' on SSD' })
    & $line ($pf.Count -gt 0 -and $pfHdd.Count -eq 0 -and -not $pfSmall) $pfText
    $ui.FixPage.Content = if ($pfHdd -or $pf.Count -eq 0) { "Move pagefile to SSD" } else { "Set pagefile to 32 GB" }
    $ui.FixPage.Visibility = if ($pfHdd.Count -gt 0 -or $pf.Count -eq 0 -or $pfSmall) { 'Visible' } else { 'Collapsed' }
    $ready = (Get-State).shaders -eq (Get-BuildId)
    & $line $ready ($(if ($ready) { 'Shaders ready for this build' } else { 'Shaders to prepare: ~4 minutes, one-time (done on launch)' }))
    $procs = @(Get-Process -Name $heavy -ErrorAction SilentlyContinue)
    if ($procs) {
        $mb = ($procs | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB
        & $line $false ('Memory-heavy programs running: {0} ({1:N0} MB)' -f (($procs | Select-Object -ExpandProperty ProcessName -Unique) -join ', '), $mb)
        $ui.CloseApps.Visibility = 'Visible'
    } else { & $line $true 'No heavy background programs open'; $ui.CloseApps.Visibility = 'Collapsed' }
}
function Show-Play {
    $g = Get-Gfx; $tier = Get-PresetOf $g
    $ui.PlaySub.Text = '{0} ({1} GB)  ·  {2}  ·  {3} GB RAM' -f $script:pc.Gpu, $script:pc.VramGb, $script:pc.Cpu, $script:pc.RamGb
    $ui.PlayPreset.Text = 'Graphics: ' + $(if ($tier -eq 'custom') { 'Custom settings' } else { $presets[$tier].title })
    $res = @{ s720 = '1280 × 720'; x1080 = '1920 × 1080'; x1440 = '2560 × 1440' }[$g.res]
    $parts = @($res, $(if ($g.fps -ge 1000) { 'unlimited fps' } else { "up to $($g.fps) fps" }),
        $(if ($g.particles) { 'particles' } else { 'no particles' }), $(if ($g.mirrors) { 'mirror reflections' } else { 'no mirror reflections' }))
    if ($g.ondemand) { $parts += 'textures on demand' }
    if ($g.tex512) { $parts += '512×512 textures' }
    if ($g.dlss -ne 'off') { $parts += 'DLSS ' + @{ performance = 'Performance'; balanced = 'Balanced'; quality = 'Quality' }[$g.dlss] }
    if ($g.fg) { $parts += 'frame generation' }
    $ui.PlayDetail.Text = ($parts -join '  ·  ') + '  ·  ' + $(if (Test-Path $keysFile) { 'custom keys' } else { 'default keys' })
    Show-Checks
    $ui.PlayWarn.Text = if ($script:problems -eq 1) { '1 item to review in "My PC" before playing' } else { "$($script:problems) items to review in `"My PC`" before playing" }
    $ui.PlayWarn.Visibility = if ($script:problems) { 'Visible' } else { 'Collapsed' }
}

# Summary of a run from its log (lines written every 5 s), skipping the first minute and menus.
function Get-RunSummary([string]$path) {
    $rx = '^(\S+)Z\s+INFO victory_gpu::host: ([\d.]+) fps, ([\d.]+) ms/frame \(([\d.]+) preparing: copies ([\d.]+) ms [\d.]+ MB, textures [\d.]+ ms [\d.]+ MB; [\d.]+ on the GPU; ([\d.]+) copying back [\d.]+ MB\), (\d+) draws/frame'
    $rows = New-Object System.Collections.Generic.List[object]; $start = $null
    $inv = [Globalization.CultureInfo]::InvariantCulture
    foreach ($raw in [IO.File]::ReadLines($path)) {
        $l = $raw -replace "$([char]27)\[[0-9;]*m", ''
        if ($l -notmatch $rx) { continue }
        $t = [datetime]::Parse($Matches[1], $inv)
        if (-not $start) { $start = $t }
        if (($t - $start).TotalSeconds -lt 60 -or [double]$Matches[7] -lt 200) { continue }
        $rows.Add([pscustomobject]@{ fps = [double]::Parse($Matches[2], $inv); ms = [double]::Parse($Matches[3], $inv) })
    }
    if ($rows.Count -lt 3) { return $null }
    $sorted = @($rows | ForEach-Object fps | Sort-Object)
    $low = @($sorted | Select-Object -First ([math]::Max(1, [int]($rows.Count / 10))))
    [pscustomobject]@{ name = [IO.Path]::GetFileNameWithoutExtension($path) -replace '^(foxhound|victory-nvidia)-', ''
        minutes = [math]::Round($rows.Count * 5 / 60, 1); fps = $sorted[[int][math]::Floor($sorted.Count / 2)]; worst = ($low | Measure-Object -Average).Average }
}
function Show-Summary {
    Show-Page 'NavPlay'
    $files = @(Get-ChildItem (Join-Path $logs '*.log') -Include 'foxhound-*.log', 'victory-nvidia-*.log' -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -Last 4)
    if (-not $files) { Add-Log 'No recorded runs found'; return }
    Add-Log 'Recent runs (in-game only):'
    foreach ($f in $files) {
        $r = Get-RunSummary $f.FullName
        if (-not $r) { Add-Log ('  {0}: too short to measure' -f $f.BaseName); continue }
        Add-Log ('  {0}  ·  {1:N1} fps (worst moments {2:N1})  ·  {3} min' -f $r.name, $r.fps, $r.worst, $r.minutes)
    }
}

# ---- steps (hidden processes tracked by a timer so the window stays responsive)
$script:queue = New-Object System.Collections.Generic.Queue[object]
$script:current = $null
$timer = New-Object Windows.Threading.DispatcherTimer
$timer.Interval = [TimeSpan]::FromMilliseconds(300)
function Set-Busy([bool]$b) { foreach ($n in 'Go', 'Prep', 'Summary', 'FixPage', 'FixSsd', 'CloseApps', 'PickGame') { $ui[$n].IsEnabled = -not $b } }

function Start-Steps([bool]$andPlay) {
    if (-not (Test-Path $Exe)) { if (-not (Select-Game)) { return } }
    Show-Page 'NavPlay'
    Set-Busy $true; $ui.Log.Clear(); Set-Progress 0 ''
    $env:VICTORY_GAME_DIR = Split-Path $Exe
    $build = Get-BuildId
    $shaders = Join-Path (Split-Path $Exe) 'shaders.rpf'
    $link = Get-Item $shaders -Force -ErrorAction SilentlyContinue
    if ($link -and $link.LinkType) { $shaders = @($link.Target)[0] }   # command does not follow symlinks
    $todo = (Get-State).shaders -ne $build
    $n = 1; $total = 1 + [int]$todo
    if ($todo) { $script:queue.Enqueue(@{ kind = 'shaders'; name = "Step $n of $total · shader translation"; args = @('shaders', $shaders); from = 0; to = 40 }); $n++ }
    else { Add-Log 'Shaders already ready for this build: step skipped' }
    $script:queue.Enqueue(@{ kind = 'warm'; name = "Step $n of $total · driver pipeline compilation"; args = @('warm', '--used'); from = $(if ($todo) { 40 } else { 0 }); to = 100 })
    if ($andPlay) { $script:queue.Enqueue(@{ kind = 'play' }) }
    Start-Next
}
function Start-Next {
    if ($script:queue.Count -eq 0) { $ui.Step.Text = 'Ready'; Set-Progress 100 '100%'; Set-Busy $false; Show-Play; return }
    $s = $script:queue.Dequeue()
    if ($s.kind -eq 'play') { Start-Game; return }
    $ui.Step.Text = $s.name; Set-Progress $s.from ''; Add-Log ($s.name + '…')
    $out = Join-Path $logs ('lanceur-' + $s.kind + '.txt')
    Remove-Item $out, ($out + '.err') -ErrorAction SilentlyContinue
    $p = Start-Process -FilePath $victory -ArgumentList ($s.args | ForEach-Object { '"' + $_ + '"' }) -WorkingDirectory $repo -WindowStyle Hidden -PassThru `
        -RedirectStandardOutput $out -RedirectStandardError ($out + '.err')
    $null = $p.Handle   # without this, ExitCode stays empty after the process exits
    $expected = if ($s.kind -eq 'shaders') { [int](@((Get-State).shaderCount, 25667) | Where-Object { $_ } | Select-Object -First 1) } else { 0 }
    $script:current = @{ step = $s; proc = $p; out = $out; seen = 0; t0 = Get-Date; total = $expected; count = 0 }
    $timer.Start()
}
$timer.Add_Tick({
    $c = $script:current; if (-not $c) { $timer.Stop(); return }
    $lines = try { @(Get-Content $c.out -ErrorAction Stop) } catch { @() }
    if ($lines.Count -gt $c.seen) {
        foreach ($l in $lines[$c.seen..($lines.Count - 1)]) {
            if ($l -match '^(\d+) shaders in the cache') { $c.count = [int]$Matches[1] }
            elseif ($l -match '(\d+) to make') { $c.total = [int]$Matches[1]; Add-Log ('{0} pipelines to compile' -f $c.total) }
            elseif ($l -match '^(\d+) of (\d+),') { $c.count = [int]$Matches[1]; $c.total = [int]$Matches[2] }
        }
        $c.seen = $lines.Count
    }
    $secs = ((Get-Date) - $c.t0).TotalSeconds
    $span = $c.step.to - $c.step.from
    if ($c.total -gt 0) {
        $frac = [math]::Min(1, $c.count / $c.total)
        $left = if ($frac -gt 0.03 -and $frac -lt 1) { ' · ~{0:N0}s left' -f ($secs / $frac - $secs) } else { '' }
        Set-Progress ($c.step.from + $span * $frac) ('{0:N0}%{1}' -f ($c.step.from + $span * $frac), $left)
    } else { Set-Progress ($c.step.from + [math]::Min($span * 0.1, $secs / 10)) ('{0:N0} s' -f $secs) }
    if ($c.proc.HasExited) {
        $timer.Stop(); $script:current = $null
        if ($c.proc.ExitCode -eq 0) {
            Add-Log ('Completed in {0:N0} s' -f $secs)
            if ($c.step.kind -eq 'shaders') { $st = Get-State; $st.shaders = Get-BuildId; if ($c.count) { $st.shaderCount = $c.count }; Save-State $st }
        } else {
            Add-Log ('Error (exit code {0}): see {1}.err' -f $c.proc.ExitCode, $c.out)
            Get-Content ($c.out + '.err') -Tail 3 -ErrorAction SilentlyContinue | ForEach-Object { Add-Log $_ }
        }
        Start-Next
    }
})

# What the launcher passes to play-foxhound.ps1 for the selected settings (without launching): tested by -Lines below.
function Get-StartLines {
    $g = Get-Gfx
    # F1 menu writes its choices to victory-settings.txt, overriding the launcher: strip graphics keys handled here and keep the rest.
    $keep = @(Get-MenuLines | Where-Object { $_ -notmatch '^\s*VICTORY_MENU_(RES|CONSOLE|FPS|DLSS|FRAMEGEN)\s*=' })
    if ($keep.Count -ne @(Get-MenuLines).Count) { Set-Content $menuFile $keep -Encoding ASCII }
    $q = { param($v) "'" + ($v -replace "'", "''") + "'" }
    # Game constants used in place (no per-frame copy): 12.2 fps vs 11.5 fps average across 8 and 5 runs
    # of the intro scene (Ryzen 5 3600, RTX 3060, Nov 28), 24 MB copied per frame instead of 34.
    $more = [ordered]@{ VICTORY_PLACED_ORDER = '1'; VICTORY_PORT_CONSTANTS = '1' }
    # Loading: on smaller CPUs, fewer decompression threads leave more CPU for the game.
    $threads = [Environment]::ProcessorCount
    if ($threads -le 12) { $more.VICTORY_DSTORAGE_WORKERS = '4' } elseif ($threads -le 16) { $more.VICTORY_DSTORAGE_WORKERS = '6' }
    if ($g.ondemand) { $more.VICTORY_LEVELS_ON_DEMAND = '1' }
    # 512 textures: larger mip levels use no VRAM and need no copies (requires levels on demand).
    if ($g.tex512) { $more.VICTORY_LEVELS_ON_DEMAND = '1'; $more.VICTORY_TEXTURE_MAX = '512' }
    $leave = @(); if (-not $g.particles) { $leave += 'particules' }; if (-not $g.mirrors) { $leave += 'miroirs' }
    $more.VICTORY_LEAVE_OUT = '02384a60fda6f2d0,731a39171b568298'   # already skipped by play-foxhound.ps1
    if ($leave) { $more.VICTORY_LEAVE_OUT_FILE = (@($leave | ForEach-Object { Join-Path $PSScriptRoot "leave-out\$_.txt" }) -join ';') }
    $mirror = Get-MirrorPlan
    if ($mirror) { $more.VICTORY_SSD_MIRROR = $mirror.dir; $more.VICTORY_SSD_MIRROR_GB = [string]$mirror.gb }
    if ((Test-Path $keysFile) -and @($script:keys.Values | Where-Object { $_ -gt 0 })) { $more.VICTORY_KEYMAP = $keysFile }
    if ($ui.ModMenu.IsChecked) { $more.VICTORY_MODMENU = '1' }
    # Lighter game settings at load time (simplified NPCs, shorter draw distance): 13.5 fps measured on
    # Ryzen 5 3600 + RTX 3060 (docs/LOW-END-PCS.md).
    $patch = Join-Path $PSScriptRoot 'data-patch\all.txt'
    if (Test-Path $patch) { $more.VICTORY_DATA_PATCH = $patch }
    # 12 GB GPUs or less: stop textures at 80% of GPU memory instead of 93%. Two city-chase crashes
    # (RTX 3060, Nov 28) happened with VRAM nearly full (10,018 MB of 10,579 MB).
    if ($script:pc.VramGb -le 12) { $more.VICTORY_TEXTURE_ROOM_PERCENT = '80' }
    $lines = @('$more = @{}') + ($more.Keys | ForEach-Object { '$more.' + $_ + ' = ' + (& $q $more[$_]) })
    $up = "-Dlss $($g.dlss)"
    $fsr = Get-FsrDir
    if ($g.fg -and $g.dlss -ne 'off' -and $fsr) { $up += ' -FrameGen -FgType fsr'; $lines = @('$env:VICTORY_FIDELITYFX_DIR = ' + (& $q $fsr)) + $lines }
    $res = @{ s720 = '-SeriesS'; x1080 = '-Res 1080to1440'; x1440 = '-Res 1440' }[$g.res]
    $lines += "& $(& $q $play) -Exe $(& $q $Exe) -Fps $($g.fps) $up $res -More `$more"
    $lines
}
function Start-Game {
    $starter = Join-Path $data 'lancer-jeu.ps1'
    Set-Content $starter (Get-StartLines) -Encoding UTF8
    $ui.Step.Text = 'Starting game'; Set-Progress 100 '100%'
    Start-Process powershell -WindowStyle Minimized -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $starter | Out-Null
    Add-Log 'Starting the game: the initial black screen is normal. In-game, press F1 for layer settings. You can close this launcher.'
    Set-Busy $false
}

# ---- fixes (admin privileges: Windows will prompt for permission)
function Invoke-Admin([string]$file, [string[]]$extra, [string]$what) {
    $log = Join-Path $env:TEMP ([IO.Path]::GetFileNameWithoutExtension($file) + '.log')
    Remove-Item $log -ErrorAction SilentlyContinue
    try { Start-Process powershell -Verb RunAs -Wait -ArgumentList (@('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$file`"") + $extra) -ErrorAction Stop }
    catch { Add-Log "$what : cancelled"; return }
    Get-Content $log -ErrorAction SilentlyContinue | ForEach-Object { Add-Log $_ }
}
$ui.FixPage.Add_Click({
    $c = (Get-PSDrive C).Free / 1GB
    if ($c -lt 28) { [Windows.MessageBox]::Show(('Not enough space on C: ({0:N0} GB free, 28 GB needed).' -f $c)) | Out-Null; return }
    $f = Join-Path $env:TEMP 'pagefile_ssd.ps1'
    Set-Content $f -Encoding UTF8 -Value @'
$log = Join-Path $env:TEMP 'pagefile_ssd.log'
try {
    $cs = Get-CimInstance Win32_ComputerSystem
    if ($cs.AutomaticManagedPagefile) { Set-CimInstance -InputObject $cs -Property @{ AutomaticManagedPagefile = $false } }
    Get-CimInstance Win32_PageFileSetting | Where-Object { $_.Name -notlike 'C:*' } | Remove-CimInstance
    $c = Get-CimInstance Win32_PageFileSetting | Where-Object { $_.Name -like 'C:*' }
    if ($c) { Set-CimInstance -InputObject $c -Property @{ InitialSize = [uint32]32768; MaximumSize = [uint32]32768 } }
    else { New-CimInstance -ClassName Win32_PageFileSetting -Property @{ Name = 'C:\pagefile.sys'; InitialSize = [uint32]32768; MaximumSize = [uint32]32768 } | Out-Null }
    "Pagefile: C:\pagefile.sys set to 32 GB. Restart your PC for it to take effect." | Set-Content $log
} catch { "Error: $($_.Exception.Message)" | Set-Content $log }
'@
    Invoke-Admin $f @() "Pagefile"; Show-Checks
})
$ui.FixSsd.Add_Click({ Invoke-Admin $ssdScript @('-Game', ('"' + (Split-Path $Exe) + '"')) 'Move game files to SSD'; Show-Checks })
$ui.CloseApps.Add_Click({
    Get-Process -Name $heavy -ErrorAction SilentlyContinue | ForEach-Object { try { $_.CloseMainWindow() | Out-Null } catch {} }
    Start-Sleep -Milliseconds 1500
    Get-Process -Name $heavy -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    Show-Checks
})
$ui.PickGame.Add_Click({ if (Select-Game) { Show-Checks } })
$ui.Go.Add_Click({ Start-Steps $true })
$ui.Prep.Add_Click({ Start-Steps $false })
$ui.Summary.Add_Click({ Show-Summary })

if (-not (Test-Path $victory)) { [Windows.MessageBox]::Show("Not found: $victory") | Out-Null; return }
$ui.Build.Text = 'Build ' + (Get-Item $victory).LastWriteTime.ToString('yyyy-MM-dd HH:mm') + "`nNo game files included."
# Tests: -Lines outputs launch args without UI; -Shot 'NavGfx|file.png' captures a page screenshot.
if ($Lines) { Get-StartLines; return }
Show-Play
if ($Shot -match '^(\w+)\|(.+)$') {
    $script:shotNav = $Matches[1]; $script:shotFile = $Matches[2]
    $win.Add_ContentRendered({
        Show-Page $script:shotNav
        if ($TestKey -match '^(\w+)\|(\d+)$') {   # test: assign key <n> to part <id> as if pressed
            $script:capture = $Matches[1]
            $ev = New-Object Windows.Input.KeyEventArgs ([Windows.Input.Keyboard]::PrimaryDevice), ([Windows.PresentationSource]::FromVisual($win)), 0, ([Windows.Input.KeyInterop]::KeyFromVirtualKey([int]$Matches[2]))
            $ev.RoutedEvent = [Windows.Input.Keyboard]::PreviewKeyDownEvent
            $win.RaiseEvent($ev)
        }
        $win.Dispatcher.Invoke([action]{}, [Windows.Threading.DispatcherPriority]::ApplicationIdle)
        $bmp = New-Object Windows.Media.Imaging.RenderTargetBitmap ([int]$win.ActualWidth), ([int]$win.ActualHeight), 96, 96, ([Windows.Media.PixelFormats]::Pbgra32)
        $bmp.Render($win.Content)
        $enc = New-Object Windows.Media.Imaging.PngBitmapEncoder; $enc.Frames.Add([Windows.Media.Imaging.BitmapFrame]::Create($bmp))
        $fs = [IO.File]::Create($script:shotFile); $enc.Save($fs); $fs.Close(); $win.Close()
    })
}
[void]$win.ShowDialog()
