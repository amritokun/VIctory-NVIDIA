# Lanceur de la « Version PC » : quatre pages (Jouer, Graphismes, Touches, Mon PC). Il ne contient et ne copie aucun
# fichier du jeu : il pointe vers le dossier du jeu choisi par le joueur. Il prépare les shaders et les pipelines avec
# un vrai pourcentage, applique les réglages graphiques et les touches du clavier, puis lance le jeu par
# play-foxhound.ps1. Ouvert par Jouer.cmd (dossier Version PC) ou LANCER.cmd (dépôt).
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
# Réglages du joueur : dans « reglages » à côté de « moteur » (dossier Version PC), sinon avec les données de la couche.
$settingsDir = if ((Split-Path $repo -Leaf) -eq 'moteur') { Join-Path (Split-Path $repo -Parent) 'reglages' } else { $data }
New-Item -ItemType Directory -Force -Path $settingsDir | Out-Null
$stateFile = Join-Path $settingsDir 'lanceur.json'
$keysFile = Join-Path $settingsDir 'touches.txt'
$menuFile = Join-Path $repo 'victory-settings.txt'
$heavy = 'Discord', 'chrome', 'msedge', 'brave', 'opera', 'firefox', 'Spotify', 'steamwebhelper', 'EpicGamesLauncher', 'Teams'
$hot = 'shaders.rpf', 'packs.rpf', 'anim.rpf', 'data\ttdb\props'
# Fichiers d'AMD pour la génération d'images FSR 3 : là où `victory get-fsr` les met, sinon dans le dossier de la couche.
$fsrDirs = (Join-Path $data 'amd-fidelityfx'), (Join-Path $repo 'amd-sdk\FidelityFX\bin')
function Get-FsrDir { $fsrDirs | Where-Object { Test-Path (Join-Path $_ 'amd_fidelityfx_framegeneration_dx12.dll') } | Select-Object -First 1 }

# Préréglages graphiques. res : s720 (profil Series S), x1080 ou x1440 (profil Series X).
$presets = [ordered]@{
    min = @{ title = 'Minimum'; text = 'GTX 1660 / 6 Go de carte, 12 Go de RAM'; res = 's720'; fps = 15; particles = $false; mirrors = $false; ondemand = $true; dlss = 'performance'; fg = $false }
    low = @{ title = 'Recommandé'; text = 'RTX 3060 / 8 à 12 Go de carte, 16 Go de RAM'; res = 's720'; fps = 15; particles = $false; mirrors = $true; ondemand = $false; dlss = 'performance'; fg = $false }
    mid = @{ title = 'Qualité'; text = '12 Go de carte et 24 Go de RAM ou plus'; res = 'x1080'; fps = 30; particles = $true; mirrors = $true; ondemand = $false; dlss = 'quality'; fg = $false }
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

# ---- le PC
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
        Gpu = if ($gpu) { $gpu.Name } else { 'carte graphique inconnue' }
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
        Title="Taki-Victory — Version PC" Width="1040" Height="780" WindowStartupLocation="CenterScreen"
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
          <TextBlock FontSize="22" FontWeight="SemiBold"><Run Foreground="#E8A33D" Text="VI"/><Run Text="ctory"/></TextBlock>
          <TextBlock Text="Version PC" Foreground="#9A9790" FontSize="12" Margin="0,2,0,0"/>
        </StackPanel>
        <TextBlock x:Name="Build" DockPanel.Dock="Bottom" Foreground="#6E6B66" FontSize="11" Margin="8,0,0,0" TextWrapping="Wrap"/>
        <StackPanel>
          <RadioButton x:Name="NavPlay" Style="{StaticResource Nav}" GroupName="nav" Content="Jouer" IsChecked="True"/>
          <RadioButton x:Name="NavGfx" Style="{StaticResource Nav}" GroupName="nav" Content="Graphismes"/>
          <RadioButton x:Name="NavKeys" Style="{StaticResource Nav}" GroupName="nav" Content="Touches"/>
          <RadioButton x:Name="NavPc" Style="{StaticResource Nav}" GroupName="nav" Content="Mon PC"/>
        </StackPanel>
      </DockPanel>
    </Border>
    <Grid Grid.Column="1" Margin="32,26,32,22">
      <Grid.RowDefinitions><RowDefinition Height="*"/><RowDefinition Height="Auto"/></Grid.RowDefinitions>

      <Grid x:Name="PagePlay">
        <Grid.RowDefinitions><RowDefinition Height="Auto"/><RowDefinition Height="Auto"/><RowDefinition Height="*"/></Grid.RowDefinitions>
        <StackPanel>
          <TextBlock Text="Jouer" Style="{StaticResource H}"/>
          <TextBlock x:Name="PlaySub" Style="{StaticResource Sub}"/>
        </StackPanel>
        <Border Grid.Row="1" Style="{StaticResource Card}">
          <StackPanel>
            <TextBlock x:Name="PlayPreset" FontSize="15" FontWeight="SemiBold"/>
            <TextBlock x:Name="PlayDetail" Foreground="#9A9790" FontSize="12" TextWrapping="Wrap" Margin="0,4,0,0"/>
            <TextBlock x:Name="PlayWarn" Foreground="#E8A33D" FontSize="12" TextWrapping="Wrap" Margin="0,8,0,0" Visibility="Collapsed"/>
            <CheckBox x:Name="ModMenu" Content="Vol libre expérimental (F6 immobile, F7 après un déplacement, F8 voler, F9 recommencer)" Margin="0,12,0,0" Foreground="#9A9790" FontSize="12"/>
          </StackPanel>
        </Border>
        <Border Grid.Row="2" Style="{StaticResource Card}">
          <DockPanel>
            <TextBlock DockPanel.Dock="Top" Text="Journal" Style="{StaticResource L}"/>
            <TextBox x:Name="Log" Background="#15171A" Foreground="#9A9790" BorderThickness="0" FontFamily="Consolas" FontSize="12"
                     IsReadOnly="True" TextWrapping="Wrap" VerticalScrollBarVisibility="Auto"/>
          </DockPanel>
        </Border>
      </Grid>

      <ScrollViewer x:Name="PageGfx" Visibility="Collapsed" VerticalScrollBarVisibility="Auto">
        <StackPanel>
          <TextBlock Text="Graphismes" Style="{StaticResource H}"/>
          <TextBlock Style="{StaticResource Sub}" Text="Choisis un préréglage, ou change un réglage à la main. Appliqué au prochain lancement."/>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Préréglage" Style="{StaticResource L}"/>
              <StackPanel x:Name="Presets"/>
              <TextBlock x:Name="Custom" Text="Réglages personnalisés" Foreground="#E8A33D" FontSize="12" Visibility="Collapsed"/>
            </StackPanel>
          </Border>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Définition de l'image" Style="{StaticResource L}"/>
              <WrapPanel>
                <RadioButton x:Name="ResS" GroupName="res" Content="1280 × 720 (le plus rapide)"/>
                <RadioButton x:Name="ResX1080" GroupName="res" Content="1920 × 1080"/>
                <RadioButton x:Name="ResX1440" GroupName="res" Content="2560 × 1440"/>
              </WrapPanel>
              <TextBlock Text="Limite d'images par seconde" Style="{StaticResource L}" Margin="0,8,0,8"/>
              <WrapPanel>
                <RadioButton x:Name="Fps15" GroupName="fps" Content="15 (régulier, conseillé sur PC moyen)"/>
                <RadioButton x:Name="Fps30" GroupName="fps" Content="30 (le rythme du jeu)"/>
                <RadioButton x:Name="Fps60" GroupName="fps" Content="60"/>
                <RadioButton x:Name="FpsFree" GroupName="fps" Content="Sans limite"/>
              </WrapPanel>
            </StackPanel>
          </Border>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Agrandissement DLSS (cartes RTX)" Style="{StaticResource L}"/>
              <WrapPanel>
                <RadioButton x:Name="DlssOff" GroupName="dlss" Content="Désactivé"/>
                <RadioButton x:Name="DlssPerf" GroupName="dlss" Content="Performance (le plus rapide)"/>
                <RadioButton x:Name="DlssBal" GroupName="dlss" Content="Équilibré"/>
                <RadioButton x:Name="DlssQual" GroupName="dlss" Content="Qualité"/>
              </WrapPanel>
              <CheckBox x:Name="FrameGen" Content="Génération d'images FSR 3 (demande DLSS ; déconseillée : a rempli la mémoire de la carte en ville)" Margin="0,6,0,6"/>
              <TextBlock x:Name="UpNote" Foreground="#9A9790" FontSize="12" TextWrapping="Wrap"/>
              <Button x:Name="GetFsr" Content="Télécharger les fichiers AMD (30 Mo)" HorizontalAlignment="Left" Margin="0,8,0,0" Visibility="Collapsed"/>
            </StackPanel>
          </Border>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Détails" Style="{StaticResource L}"/>
              <CheckBox x:Name="Particles" Content="Particules (fumée, étincelles, éclaboussures)"/>
              <CheckBox x:Name="Mirrors" Content="Reflets des miroirs"/>
              <CheckBox x:Name="OnDemand" Content="Textures chargées à la demande (moins de mémoire, détails qui arrivent plus tard)"/>
              <CheckBox x:Name="Tex512" Content="Textures limitées à 512 × 512 (bien moins de mémoire et de copies, image plus floue de près)"/>
              <CheckBox x:Name="Fullscreen" Content="Plein écran sans bordure" Margin="0"/>
            </StackPanel>
          </Border>
        </StackPanel>
      </ScrollViewer>

      <Grid x:Name="PageKeys" Visibility="Collapsed">
        <Grid.RowDefinitions><RowDefinition Height="Auto"/><RowDefinition Height="*"/><RowDefinition Height="Auto"/></Grid.RowDefinitions>
        <StackPanel>
          <TextBlock Text="Touches" Style="{StaticResource H}"/>
          <TextBlock Style="{StaticResource Sub}" Text="Le jeu attend une manette : chaque touche du clavier joue le rôle d'un bouton. Clique sur une touche puis appuie sur celle que tu veux. Une manette branchée fonctionne en même temps."/>
        </StackPanel>
        <Border Grid.Row="1" Style="{StaticResource Card}" Padding="20,8">
          <ScrollViewer VerticalScrollBarVisibility="Auto"><StackPanel x:Name="Keys" Margin="0,0,12,0"/></ScrollViewer>
        </Border>
        <DockPanel Grid.Row="2" LastChildFill="False" Margin="0,0,0,12">
          <Button x:Name="KeysReset" Content="Rétablir les touches d'origine"/>
          <TextBlock x:Name="KeysNote" Foreground="#9A9790" FontSize="12" VerticalAlignment="Center" Margin="8,0,0,0"/>
        </DockPanel>
      </Grid>

      <ScrollViewer x:Name="PagePc" Visibility="Collapsed" VerticalScrollBarVisibility="Auto">
        <StackPanel>
          <TextBlock Text="Mon PC" Style="{StaticResource H}"/>
          <TextBlock x:Name="PcSub" Style="{StaticResource Sub}"/>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Vérifications" Style="{StaticResource L}"/>
              <StackPanel x:Name="Checks"/>
              <WrapPanel Margin="0,8,0,0">
                <Button x:Name="FixPage" Content="Fichier d'échange sur le SSD" Visibility="Collapsed"/>
                <Button x:Name="FixSsd" Content="Fichiers du jeu sur le SSD" Visibility="Collapsed"/>
                <Button x:Name="CloseApps" Content="Fermer ces programmes" Visibility="Collapsed"/>
              </WrapPanel>
            </StackPanel>
          </Border>
          <Border Style="{StaticResource Card}">
            <StackPanel>
              <TextBlock Text="Dossier du jeu" Style="{StaticResource L}"/>
              <TextBlock x:Name="GamePath" Foreground="#9A9790" FontSize="12" TextWrapping="Wrap" Margin="0,0,0,10"/>
              <WrapPanel>
                <Button x:Name="PickGame" Content="Choisir le dossier du jeu"/>
                <Button x:Name="Summary" Content="Résumé des dernières parties"/>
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
            <TextBlock x:Name="Step" Text="Prêt" FontSize="13" FontWeight="SemiBold" TextTrimming="CharacterEllipsis"/>
          </DockPanel>
          <ProgressBar x:Name="Bar" Height="6" Margin="0,8,0,0" Minimum="0" Maximum="100" Background="#24272C" Foreground="#E8A33D" BorderThickness="0"/>
        </StackPanel>
        <Button x:Name="Prep" Grid.Column="1" Content="Préparer seulement" VerticalAlignment="Center"/>
        <Button x:Name="Go" Grid.Column="2" Content="JOUER" Background="#E9E7E2" Foreground="#0E0F11" BorderBrush="#E9E7E2" FontWeight="SemiBold" FontSize="15" Padding="44,12" Margin="0"/>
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
function Set-Progress([double]$v, [string]$label) { $ui.Bar.Value = [math]::Min(100, [math]::Max(0, $v)); $ui.Pct.Text = if ($label) { $label } else { '{0:N0} %' -f $ui.Bar.Value } }

# ---- pages
$pages = [ordered]@{ NavPlay = 'PagePlay'; NavGfx = 'PageGfx'; NavKeys = 'PageKeys'; NavPc = 'PagePc' }
function Show-Page([string]$nav) {
    foreach ($k in $pages.Keys) { $ui[$pages[$k]].Visibility = if ($k -eq $nav) { 'Visible' } else { 'Collapsed' } }
    if (-not $ui[$nav].IsChecked) { $ui[$nav].IsChecked = $true }
    Stop-Capture
    if ($nav -eq 'NavPlay') { Show-Play } elseif ($nav -eq 'NavPc') { Show-Checks }
}
foreach ($k in $pages.Keys) { $ui[$k].Tag = $k; $ui[$k].Add_Checked({ Show-Page $this.Tag }) }

# ---- dossier du jeu
$state = Get-State
if (-not $Exe) { $Exe = if ($state.exe -and (Test-Path $state.exe)) { $state.exe } else { 'D:\Games\GTA5\game_scarlett_master.exe' } }
function Select-Game {
    $dlg = New-Object System.Windows.Forms.FolderBrowserDialog
    $dlg.Description = 'Dossier de ton jeu (celui qui contient game_scarlett_master.exe)'
    if ($dlg.ShowDialog() -eq 'OK') {
        $candidate = Join-Path $dlg.SelectedPath 'game_scarlett_master.exe'
        if (Test-Path $candidate) { $script:Exe = $candidate; $s = Get-State; $s.exe = $candidate; Save-State $s; return $true }
        [Windows.MessageBox]::Show('Pas de game_scarlett_master.exe dans ce dossier.') | Out-Null
    }
    $false
}

# ---- graphismes
$script:applying = $false
$suggested = Get-SuggestedTier ($script:pc = Get-Pc)
# DLSS ne marche que sur les cartes RTX ; la génération d'images FSR 3 de la couche a besoin de DLSS.
$script:rtx = $script:pc.Gpu -match 'RTX'
function Update-Upscale {
    foreach ($n in 'DlssOff', 'DlssPerf', 'DlssBal', 'DlssQual', 'FrameGen') { $ui[$n].IsEnabled = $script:rtx }
    $missing = $script:rtx -and -not (Get-FsrDir)
    $ui.GetFsr.Visibility = if ($missing) { 'Visible' } else { 'Collapsed' }
    $ui.UpNote.Text = if (-not $script:rtx) { 'Ta carte n''est pas une RTX : DLSS et la génération d''images de la couche ne sont pas disponibles.' }
        elseif ($missing) { 'La génération d''images a besoin de deux fichiers d''AMD, téléchargés depuis le GitHub d''AMD.' }
        else { 'Mesuré sur RTX 3060 et Ryzen 5 3600 : 9 images/s sans DLSS, 11 avec DLSS Performance.' }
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
    $t1.Text = $presets[$k].title + $(if ($k -eq $suggested) { '   (conseillé pour ton PC)' } else { '' })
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
    $ui.GetFsr.IsEnabled = $false; $ui.UpNote.Text = 'Téléchargement en cours…'
    $win.Dispatcher.Invoke([action]{}, [Windows.Threading.DispatcherPriority]::Render)
    Start-Process -FilePath $victory -ArgumentList 'get-fsr' -WorkingDirectory $repo -WindowStyle Hidden -Wait
    $ui.GetFsr.IsEnabled = $true; Update-Upscale
    if (-not (Get-FsrDir)) { $ui.UpNote.Text = 'Le téléchargement a échoué : vérifie la connexion et réessaie.' }
})
Update-Upscale
# Plein écran : c'est un choix du menu F1 du jeu (victory-settings.txt), lu et écrit ici pour qu'il n'y ait qu'un réglage.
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

# ---- touches : chaque ligne de touches.txt est « partie de la manette = touche virtuelle » (VICTORY_KEYMAP)
$actions = @(
    @{ id = 'move_up'; label = 'Avancer'; pad = 'stick gauche'; scan = 0x11 }
    @{ id = 'move_down'; label = 'Reculer'; pad = 'stick gauche'; scan = 0x1F }
    @{ id = 'move_left'; label = 'Aller à gauche'; pad = 'stick gauche'; scan = 0x1E }
    @{ id = 'move_right'; label = 'Aller à droite'; pad = 'stick gauche'; scan = 0x20 }
    @{ id = 'look_up'; label = 'Caméra vers le haut'; pad = 'stick droit'; scan = 0x17 }
    @{ id = 'look_down'; label = 'Caméra vers le bas'; pad = 'stick droit'; scan = 0x25 }
    @{ id = 'look_left'; label = 'Caméra à gauche'; pad = 'stick droit'; scan = 0x24 }
    @{ id = 'look_right'; label = 'Caméra à droite'; pad = 'stick droit'; scan = 0x26 }
    @{ id = 'a'; label = 'Bouton A'; pad = 'valider'; vk = 13 }
    @{ id = 'b'; label = 'Bouton B'; pad = 'retour'; vk = 8 }
    @{ id = 'x'; label = 'Bouton X'; pad = ''; scan = 0x2D }
    @{ id = 'y'; label = 'Bouton Y'; pad = ''; scan = 0x15 }
    @{ id = 'lt'; label = 'Gâchette gauche'; pad = 'LT'; scan = 0x2C }
    @{ id = 'rt'; label = 'Gâchette droite'; pad = 'RT'; scan = 0x2E }
    @{ id = 'lb'; label = 'Bouton haut gauche'; pad = 'LB'; scan = 0x10 }
    @{ id = 'rb'; label = 'Bouton haut droit'; pad = 'RB'; scan = 0x12 }
    @{ id = 'ls'; label = 'Clic du stick gauche'; pad = 'L3'; scan = 0x21 }
    @{ id = 'rs'; label = 'Clic du stick droit'; pad = 'R3'; scan = 0x23 }
    @{ id = 'up'; label = 'Croix : haut'; pad = ''; vk = 38 }
    @{ id = 'down'; label = 'Croix : bas'; pad = ''; vk = 40 }
    @{ id = 'left'; label = 'Croix : gauche'; pad = ''; vk = 37 }
    @{ id = 'right'; label = 'Croix : droite'; pad = ''; vk = 39 }
    @{ id = 'menu'; label = 'Menu (pause)'; pad = ''; vk = 27 }
    @{ id = 'view'; label = 'Vue'; pad = ''; vk = 9 }
)
$keyNames = @{ 8 = 'Retour arrière'; 9 = 'Tab'; 13 = 'Entrée'; 20 = 'Verr. maj'; 27 = 'Échap'; 32 = 'Espace'; 33 = 'Page préc.'; 34 = 'Page suiv.'; 35 = 'Fin'; 36 = 'Début'
    37 = 'Flèche gauche'; 38 = 'Flèche haut'; 39 = 'Flèche droite'; 40 = 'Flèche bas'; 45 = 'Inser'; 46 = 'Suppr'
    160 = 'Maj gauche'; 161 = 'Maj droite'; 162 = 'Ctrl gauche'; 163 = 'Ctrl droit'; 164 = 'Alt gauche'; 165 = 'Alt droit' }
function Get-KeyName([int]$vk) {
    if ($vk -le 0) { return '—' }
    if ($keyNames.ContainsKey($vk)) { return $keyNames[$vk] }
    if ($vk -ge 96 -and $vk -le 105) { return 'Pavé num. ' + ($vk - 96) }
    if ($vk -ge 112 -and $vk -le 135) { return 'F' + ($vk - 111) }
    $c = [Win.U]::MapVirtualKeyW([uint32]$vk, 2) -band 0x7FFF
    if ($c -gt 32) { return ([string][char]$c).ToUpper() }
    "Touche $vk"
}
# Les touches d'origine de la couche sont définies par leur place sur le clavier : ici, ce que ce clavier y imprime.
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
    $lines = @('# Touches du clavier pour la manette du jeu, ecrit par le lanceur : partie = numero de touche Windows')
    foreach ($a in $actions) { if ($script:keys[$a.id] -gt 0) { $lines += ('{0} = {1}' -f $a.id, $script:keys[$a.id]) } }
    Set-Content $keysFile $lines -Encoding ASCII
}
$script:keys = Read-Keys
$script:capture = $null
$script:keyButtons = @{}
function Update-Keys {
    foreach ($a in $actions) { $script:keyButtons[$a.id].Content = Get-KeyName $script:keys[$a.id]; $script:keyButtons[$a.id].BorderBrush = '#2E3137' }
    $ui.KeysNote.Text = if (Test-Path $keysFile) { 'Touches personnalisées' } else { 'Touches d''origine' }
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
        Stop-Capture; $script:capture = $this.Tag; $this.Content = 'Appuie sur une touche…'; $this.BorderBrush = '#E8A33D'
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
    # F1 et F3 sont les menus de la couche ; les touches Windows sortent du jeu.
    if ($vk -lt 8 -or $vk -in 112, 114, 91, 92) { $ui.KeysNote.Text = 'Cette touche est réservée, choisis-en une autre'; return }
    foreach ($a in $actions) { if ($a.id -ne $script:capture -and $script:keys[$a.id] -eq $vk) { $script:keys[$a.id] = 0 } }
    $script:keys[$script:capture] = $vk; $script:capture = $null
    Save-Keys; Update-Keys
    $empty = @($actions | Where-Object { $script:keys[$_.id] -le 0 })
    if ($empty) { $ui.KeysNote.Text = 'Sans touche : ' + (($empty | ForEach-Object { $_.label }) -join ', ') }
})
$ui.KeysReset.Add_Click({ Stop-Capture; Remove-Item $keysFile -ErrorAction SilentlyContinue; $script:keys = Read-Keys; Update-Keys })
Update-Keys

# ---- vérifications
function Get-MirrorPlan {
    if (-not (Test-Path $Exe) -or (Get-DriveKind $Exe) -eq 'SSD') { return $null }
    $sys = $env:SystemDrive
    if ((Get-DriveKind "$sys\") -ne 'SSD' -or $sys.Substring(0, 1) -eq (Split-Path $Exe).Substring(0, 1)) { return $null }
    $dir = "$sys\VIctorySSD\miroir"
    # La place que le miroir occupe déjà compte comme disponible pour lui (sinon il se bride en grossissant) ;
    # 12 Go restent toujours libres pour Windows.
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
    $ui.PcSub.Text = '{0} ({1} Go)  ·  {2}  ·  {3} Go de RAM' -f $pc.Gpu, $pc.VramGb, $pc.Cpu, $pc.RamGb
    $free = (Get-CimInstance Win32_OperatingSystem).FreePhysicalMemory / 1MB
    & $line ($pc.RamGb -ge 12) ('Mémoire : {0} Go ({1:N1} Go libres){2}' -f $pc.RamGb, $free, $(if ($pc.RamGb -lt 12) { ' : sous le minimum de 12 Go' } else { '' }))
    $gameOk = Test-Path $Exe
    $ui.GamePath.Text = if ($gameOk) { Split-Path $Exe } else { "Introuvable : $Exe" }
    & $line $gameOk ($(if ($gameOk) { 'Jeu trouvé' } else { 'Jeu introuvable : choisis son dossier ci-dessous' }))
    if ($gameOk) {
        $links = @($hot | Where-Object { (Get-Item (Join-Path (Split-Path $Exe) $_) -Force -ErrorAction SilentlyContinue).LinkType })
        if ((Get-DriveKind $Exe) -eq 'SSD') { & $line $true 'Jeu sur un SSD'; $ui.FixSsd.Visibility = 'Collapsed' }
        else {
            & $line ($links.Count -eq $hot.Count) ('Jeu sur un disque dur : fichiers les plus lus sur le SSD, {0} sur {1}' -f $links.Count, $hot.Count)
            $ui.FixSsd.Visibility = if ($links.Count -lt $hot.Count) { 'Visible' } else { 'Collapsed' }
        }
    }
    $mirror = Get-MirrorPlan
    if ($mirror) { & $line $true ($(if ($mirror.started) { 'Miroir SSD : les lieux déjà visités se chargent depuis le SSD' } else { 'Miroir SSD : prêt (la première visite d''un lieu charge du disque dur, les suivantes du SSD)' })) }
    $pf = @(Get-CimInstance Win32_PageFileUsage | ForEach-Object Name)
    $pfHdd = @($pf | Where-Object { (Get-DriveKind $_) -ne 'SSD' })
    # Avec 16 Go de RAM ou moins il doit faire 24 Go dès le départ : Windows ne l'agrandit pas à temps pendant un chargement.
    $pfMb = [int]((Get-CimInstance Win32_PageFileUsage | Measure-Object AllocatedBaseSize -Sum).Sum)
    $pfSmall = $pc.RamGb -le 16 -and $pfMb -lt 24000
    $pfText = "Fichier d'échange : " + ($pf -join ', ') + (' ({0:N0} Go)' -f ($pfMb / 1024)) +
        $(if ($pfHdd) { ' sur un disque dur : le PC gèle quand la mémoire est pleine' } elseif ($pfSmall) { ' : trop petit, le jeu peut manquer de mémoire et se fermer' } else { ' sur un SSD' })
    & $line ($pf.Count -gt 0 -and $pfHdd.Count -eq 0 -and -not $pfSmall) $pfText
    $ui.FixPage.Content = if ($pfHdd -or $pf.Count -eq 0) { "Fichier d'échange sur le SSD" } else { "Fichier d'échange à 32 Go" }
    $ui.FixPage.Visibility = if ($pfHdd.Count -gt 0 -or $pf.Count -eq 0 -or $pfSmall) { 'Visible' } else { 'Collapsed' }
    $ready = (Get-State).shaders -eq (Get-BuildId)
    & $line $ready ($(if ($ready) { 'Shaders prêts pour cette version' } else { 'Shaders à préparer : environ 4 minutes, une seule fois (fait au lancement)' }))
    $procs = @(Get-Process -Name $heavy -ErrorAction SilentlyContinue)
    if ($procs) {
        $mb = ($procs | Measure-Object PrivateMemorySize64 -Sum).Sum / 1MB
        & $line $false ('Programmes ouverts qui prennent de la mémoire : {0} ({1:N0} Mo)' -f (($procs | Select-Object -ExpandProperty ProcessName -Unique) -join ', '), $mb)
        $ui.CloseApps.Visibility = 'Visible'
    } else { & $line $true 'Aucun gros programme ouvert'; $ui.CloseApps.Visibility = 'Collapsed' }
}
function Show-Play {
    $g = Get-Gfx; $tier = Get-PresetOf $g
    $ui.PlaySub.Text = '{0} ({1} Go)  ·  {2}  ·  {3} Go de RAM' -f $script:pc.Gpu, $script:pc.VramGb, $script:pc.Cpu, $script:pc.RamGb
    $ui.PlayPreset.Text = 'Graphismes : ' + $(if ($tier -eq 'custom') { 'réglages personnalisés' } else { $presets[$tier].title })
    $res = @{ s720 = '1280 × 720'; x1080 = '1920 × 1080'; x1440 = '2560 × 1440' }[$g.res]
    $parts = @($res, $(if ($g.fps -ge 1000) { 'sans limite d''images' } else { "$($g.fps) images/s au plus" }),
        $(if ($g.particles) { 'particules' } else { 'sans particules' }), $(if ($g.mirrors) { 'reflets des miroirs' } else { 'sans reflets des miroirs' }))
    if ($g.ondemand) { $parts += 'textures à la demande' }
    if ($g.tex512) { $parts += 'textures 512' }
    if ($g.dlss -ne 'off') { $parts += 'DLSS ' + @{ performance = 'performance'; balanced = 'équilibré'; quality = 'qualité' }[$g.dlss] }
    if ($g.fg) { $parts += 'génération d''images' }
    $ui.PlayDetail.Text = ($parts -join '  ·  ') + '  ·  ' + $(if (Test-Path $keysFile) { 'touches personnalisées' } else { 'touches d''origine' })
    Show-Checks
    $ui.PlayWarn.Text = if ($script:problems -eq 1) { '1 point à voir dans « Mon PC » avant de jouer' } else { "$($script:problems) points à voir dans « Mon PC » avant de jouer" }
    $ui.PlayWarn.Visibility = if ($script:problems) { 'Visible' } else { 'Collapsed' }
}

# Résumé d'une partie depuis son journal (lignes écrites toutes les 5 s), sans la première minute ni les menus.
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
    if (-not $files) { Add-Log 'Aucune partie enregistrée'; return }
    Add-Log 'Dernières parties (en jeu seulement) :'
    foreach ($f in $files) {
        $r = Get-RunSummary $f.FullName
        if (-not $r) { Add-Log ('  {0} : trop courte pour être mesurée' -f $f.BaseName); continue }
        Add-Log ('  {0}  ·  {1:N1} images/s (pires moments {2:N1})  ·  {3} min' -f $r.name, $r.fps, $r.worst, $r.minutes)
    }
}

# ---- étapes (processus cachés suivis par une minuterie : la fenêtre reste fluide)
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
    if ($link -and $link.LinkType) { $shaders = @($link.Target)[0] }   # la commande ne suit pas les liens
    $todo = (Get-State).shaders -ne $build
    $n = 1; $total = 1 + [int]$todo
    if ($todo) { $script:queue.Enqueue(@{ kind = 'shaders'; name = "Étape $n sur $total · traduction des shaders"; args = @('shaders', $shaders); from = 0; to = 40 }); $n++ }
    else { Add-Log 'Shaders déjà prêts pour cette version : étape sautée' }
    $script:queue.Enqueue(@{ kind = 'warm'; name = "Étape $n sur $total · compilation des pipelines par le pilote"; args = @('warm', '--used'); from = $(if ($todo) { 40 } else { 0 }); to = 100 })
    if ($andPlay) { $script:queue.Enqueue(@{ kind = 'play' }) }
    Start-Next
}
function Start-Next {
    if ($script:queue.Count -eq 0) { $ui.Step.Text = 'Prêt'; Set-Progress 100 '100 %'; Set-Busy $false; Show-Play; return }
    $s = $script:queue.Dequeue()
    if ($s.kind -eq 'play') { Start-Game; return }
    $ui.Step.Text = $s.name; Set-Progress $s.from ''; Add-Log ($s.name + '…')
    $out = Join-Path $logs ('lanceur-' + $s.kind + '.txt')
    Remove-Item $out, ($out + '.err') -ErrorAction SilentlyContinue
    $p = Start-Process -FilePath $victory -ArgumentList ($s.args | ForEach-Object { '"' + $_ + '"' }) -WorkingDirectory $repo -WindowStyle Hidden -PassThru `
        -RedirectStandardOutput $out -RedirectStandardError ($out + '.err')
    $null = $p.Handle   # sans cela, ExitCode reste vide une fois le processus fini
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
            elseif ($l -match '(\d+) to make') { $c.total = [int]$Matches[1]; Add-Log ('{0} pipelines à compiler' -f $c.total) }
            elseif ($l -match '^(\d+) of (\d+),') { $c.count = [int]$Matches[1]; $c.total = [int]$Matches[2] }
        }
        $c.seen = $lines.Count
    }
    $secs = ((Get-Date) - $c.t0).TotalSeconds
    $span = $c.step.to - $c.step.from
    if ($c.total -gt 0) {
        $frac = [math]::Min(1, $c.count / $c.total)
        $left = if ($frac -gt 0.03 -and $frac -lt 1) { ' · encore {0:N0} s environ' -f ($secs / $frac - $secs) } else { '' }
        Set-Progress ($c.step.from + $span * $frac) ('{0:N0} %{1}' -f ($c.step.from + $span * $frac), $left)
    } else { Set-Progress ($c.step.from + [math]::Min($span * 0.1, $secs / 10)) ('{0:N0} s' -f $secs) }
    if ($c.proc.HasExited) {
        $timer.Stop(); $script:current = $null
        if ($c.proc.ExitCode -eq 0) {
            Add-Log ('Terminé en {0:N0} s' -f $secs)
            if ($c.step.kind -eq 'shaders') { $st = Get-State; $st.shaders = Get-BuildId; if ($c.count) { $st.shaderCount = $c.count }; Save-State $st }
        } else {
            Add-Log ('Erreur (code {0}) : voir {1}.err' -f $c.proc.ExitCode, $c.out)
            Get-Content ($c.out + '.err') -Tail 3 -ErrorAction SilentlyContinue | ForEach-Object { Add-Log $_ }
        }
        Start-Next
    }
})

# Ce que le lanceur passe à play-foxhound.ps1 pour les réglages choisis (sans rien lancer) : testé par -DryRun plus bas.
function Get-StartLines {
    $g = Get-Gfx
    # Le menu F1 enregistre ses choix dans victory-settings.txt, qui passent avant ceux du lanceur : on retire ceux que
    # la page Graphismes décide et on garde le reste.
    $keep = @(Get-MenuLines | Where-Object { $_ -notmatch '^\s*VICTORY_MENU_(RES|CONSOLE|FPS|DLSS|FRAMEGEN)\s*=' })
    if ($keep.Count -ne @(Get-MenuLines).Count) { Set-Content $menuFile $keep -Encoding ASCII }
    $q = { param($v) "'" + ($v -replace "'", "''") + "'" }
    # Constantes du jeu utilisées sur place (sans copie à chaque image) : 12,2 images/s contre 11,5 en moyenne sur
    # 8 et 5 parties de la scène d'intro (Ryzen 5 3600, RTX 3060, 28 nov.), 24 Mo copiés par image au lieu de 34.
    $more = [ordered]@{ VICTORY_PLACED_ORDER = '1'; VICTORY_PORT_CONSTANTS = '1' }
    # Chargement : sur les petits processeurs, moins de fils qui décompressent, pour laisser le processeur au jeu.
    $threads = [Environment]::ProcessorCount
    if ($threads -le 12) { $more.VICTORY_DSTORAGE_WORKERS = '4' } elseif ($threads -le 16) { $more.VICTORY_DSTORAGE_WORKERS = '6' }
    if ($g.ondemand) { $more.VICTORY_LEVELS_ON_DEMAND = '1' }
    # Textures 512 : les niveaux plus grands ne prennent ni mémoire de la carte ni copies (demande les niveaux à la demande).
    if ($g.tex512) { $more.VICTORY_LEVELS_ON_DEMAND = '1'; $more.VICTORY_TEXTURE_MAX = '512' }
    $leave = @(); if (-not $g.particles) { $leave += 'particules' }; if (-not $g.mirrors) { $leave += 'miroirs' }
    $more.VICTORY_LEAVE_OUT = '02384a60fda6f2d0,731a39171b568298'   # ceux que play-foxhound.ps1 laisse déjà de côté
    if ($leave) { $more.VICTORY_LEAVE_OUT_FILE = (@($leave | ForEach-Object { Join-Path $PSScriptRoot "leave-out\$_.txt" }) -join ';') }
    $mirror = Get-MirrorPlan
    if ($mirror) { $more.VICTORY_SSD_MIRROR = $mirror.dir; $more.VICTORY_SSD_MIRROR_GB = [string]$mirror.gb }
    if ((Test-Path $keysFile) -and @($script:keys.Values | Where-Object { $_ -gt 0 })) { $more.VICTORY_KEYMAP = $keysFile }
    if ($ui.ModMenu.IsChecked) { $more.VICTORY_MODMENU = '1' }
    # Réglages du jeu allégés au chargement (PNJ simplifiés, distance d'affichage réduite) : 13,5 img/s mesuré sur
    # Ryzen 5 3600 + RTX 3060 (docs/LOW-END-PCS.md).
    $patch = Join-Path $PSScriptRoot 'data-patch\all.txt'
    if (Test-Path $patch) { $more.VICTORY_DATA_PATCH = $patch }
    # Cartes de 12 Go ou moins : les textures s'arrêtent à 80 % de la mémoire de la carte au lieu de 93 %. Les deux
    # plantages d'une poursuite en ville (RTX 3060, 28/11) sont arrivés carte presque pleine (10 018 Mo sur 10 579).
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
    $ui.Step.Text = 'Le jeu démarre'; Set-Progress 100 '100 %'
    Start-Process powershell -WindowStyle Minimized -ArgumentList '-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $starter | Out-Null
    Add-Log 'Le jeu démarre : l''écran noir du début est normal. Dans le jeu, F1 ouvre les réglages de la couche. Tu peux fermer ce lanceur.'
    Set-Busy $false
}

# ---- corrections (droits administrateur : Windows demande la permission)
function Invoke-Admin([string]$file, [string[]]$extra, [string]$what) {
    $log = Join-Path $env:TEMP ([IO.Path]::GetFileNameWithoutExtension($file) + '.log')
    Remove-Item $log -ErrorAction SilentlyContinue
    try { Start-Process powershell -Verb RunAs -Wait -ArgumentList (@('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', "`"$file`"") + $extra) -ErrorAction Stop }
    catch { Add-Log "$what : annulé"; return }
    Get-Content $log -ErrorAction SilentlyContinue | ForEach-Object { Add-Log $_ }
}
$ui.FixPage.Add_Click({
    $c = (Get-PSDrive C).Free / 1GB
    if ($c -lt 28) { [Windows.MessageBox]::Show(('Pas assez de place sur C: ({0:N0} Go libres, il en faut 28).' -f $c)) | Out-Null; return }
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
    "Fichier d'echange : C:\pagefile.sys 32 Go. Redemarre le PC pour qu'il serve." | Set-Content $log
} catch { "Erreur : $($_.Exception.Message)" | Set-Content $log }
'@
    Invoke-Admin $f @() "Fichier d'échange"; Show-Checks
})
$ui.FixSsd.Add_Click({ Invoke-Admin $ssdScript @('-Game', ('"' + (Split-Path $Exe) + '"')) 'Fichiers du jeu sur le SSD'; Show-Checks })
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

if (-not (Test-Path $victory)) { [Windows.MessageBox]::Show("Introuvable : $victory") | Out-Null; return }
$ui.Build.Text = 'Couche ' + (Get-Item $victory).LastWriteTime.ToString('dd/MM/yyyy HH:mm') + "`nAucun fichier du jeu n'est inclus."
# Essais : -Lines écrit ce qui serait lancé, sans fenêtre ; -Shot 'NavGfx|fichier.png' enregistre une image de la page.
if ($Lines) { Get-StartLines; return }
Show-Play
if ($Shot -match '^(\w+)\|(.+)$') {
    $script:shotNav = $Matches[1]; $script:shotFile = $Matches[2]
    $win.Add_ContentRendered({
        Show-Page $script:shotNav
        if ($TestKey -match '^(\w+)\|(\d+)$') {   # essai : la touche <n> donnée à la partie <id>, comme si elle était pressée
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
