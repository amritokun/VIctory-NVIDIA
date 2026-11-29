# Tests for scripts\play-rig.ps1 and scripts\watch-rig.ps1, run as a user would run them (separate processes),
# in a folder of their own: VICTORY_HOME points there, so nothing of a real setup is read or changed. A stand-in
# victory.exe (compiled here) plays the game's part; no game files are used.
#
#   Invoke-Pester .\scripts\tests            (Pester 3.4, as Windows 10 ships it, or later 3.x/4.x)
#
# ASCII only.
$here = Split-Path -Parent $MyInvocation.MyCommand.Path
$scripts = Split-Path -Parent $here
$launcher = Join-Path $scripts 'play-rig.ps1'
$watcher = Join-Path $scripts 'watch-rig.ps1'

$root = Join-Path ([IO.Path]::GetTempPath()) ('play-rig-tests-' + [guid]::NewGuid().ToString('N').Substring(0, 8))
$home_ = Join-Path $root 'home'
$game = Join-Path $root 'game\game_scarlett_master.exe'
$fake = Join-Path $root 'bin\victory.exe'
New-Item -ItemType Directory -Force (Join-Path $home_ 'logs'), (Join-Path $home_ 'cache\pipelines'), (Join-Path $home_ 'data\7952987A'), (Split-Path $game), (Split-Path $fake) | Out-Null
Set-Content $game 'placeholder' -Encoding ASCII

# The stand-in: `play ... [--preload]` runs a `preload` child (exit code FAKE_PRELOAD_EXIT, 3 warm-done lines),
# then writes a 90-window play log and stays FAKE_PLAY_SECONDS; `warm ...` just stays FAKE_PLAY_SECONDS.
Add-Type -OutputType ConsoleApplication -OutputAssembly $fake -TypeDefinition @'
using System;
using System.Diagnostics;
using System.IO;
using System.Threading;
public static class Program {
    static int Seconds() { return int.Parse(Environment.GetEnvironmentVariable("FAKE_PLAY_SECONDS") ?? "2"); }
    public static int Main(string[] args) {
        string home = Environment.GetEnvironmentVariable("VICTORY_HOME");
        if (args.Length > 0 && args[0] == "warm") { Thread.Sleep(Seconds() * 1000); return 0; }
        if (args.Length > 0 && args[0] == "preload") {
            using (StreamWriter w = File.AppendText(Path.Combine(home, "cache", "pipelines", "warm-done.txt")))
                for (int i = 0; i < 3; i++) w.WriteLine("fp k" + Guid.NewGuid().ToString("N"));
            // Long enough for the launcher's watcher, which needs a few seconds to start, to see it.
            Thread.Sleep(8000);
            return int.Parse(Environment.GetEnvironmentVariable("FAKE_PRELOAD_EXIT") ?? "0");
        }
        Console.WriteLine("args: " + string.Join(" | ", args));
        if (Array.IndexOf(args, "--preload") >= 0) {
            Process child = Process.Start(new ProcessStartInfo(Process.GetCurrentProcess().MainModule.FileName, "preload C:\\game") { UseShellExecute = false });
            child.WaitForExit();
        }
        int pid = Process.GetCurrentProcess().Id;
        string log = Path.Combine(home, "logs", "victory-nvidia-play-20261128-000000-" + pid + ".log");
        using (StreamWriter w = new StreamWriter(log)) {
            w.WriteLine("# console=series-x build=release switches: VICTORY_MENU_CONSOLE=series-x VICTORY_MENU_RES=1440 VICTORY_MENU_DLSS=quality VICTORY_MENU_FRAMEGEN=2");
            DateTime t = new DateTime(2026, 11, 28, 12, 0, 0, DateTimeKind.Utc);
            for (int i = 0; i < 90; i++)
                w.WriteLine(t.AddSeconds(i).ToString("yyyy-MM-ddTHH:mm:ss.ffffffZ") + "  INFO victory_gpu::frame_times: frame times: 30 frames, median 33.3 ms, p95 40.0, p99 45.0, longest 50.0");
            w.WriteLine(t.AddSeconds(91).ToString("yyyy-MM-ddTHH:mm:ss.ffffffZ") + "  INFO victory_hle::modules::lifecycle: title suspended; ending the title");
        }
        Thread.Sleep(Seconds() * 1000);
        return 0;
    }
}
'@

function Invoke-Launcher([string[]]$more) {
    $env:VICTORY_HOME = $home_
    $all = @('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', $launcher, '-Exe', $game, '-Victory', $fake, '-NoFullscreen', '-Yes') + $more
    $out = & powershell @all 2>&1 | ForEach-Object { "$_" }
    return ($out -join "`n")
}

function New-Log([string]$name, [double[]]$ms, [string[]]$extra) {
    $t = [datetime]'2026-11-28T12:00:00'
    $lines = @('# console=series-x build=release switches: VICTORY_MENU_CONSOLE=series-x VICTORY_MENU_RES=1440 VICTORY_MENU_DLSS=quality VICTORY_MENU_FRAMEGEN=0')
    for ($i = 0; $i -lt $ms.Count; $i++) {
        $lines += ('{0:yyyy-MM-ddTHH:mm:ss}.000000Z  INFO victory_gpu::frame_times: frame times: 30 frames, median {1} ms, p95 40.0, p99 45.0, longest 50.0' -f $t.AddSeconds($i), $ms[$i].ToString([Globalization.CultureInfo]::InvariantCulture))
    }
    $lines += $extra
    $path = Join-Path $home_ "logs\$name"
    Set-Content $path $lines -Encoding ASCII
    return $path
}

function New-Runs([object[]]$rows) {
    $file = Join-Path $home_ 'rig-runs.csv'
    $rows | ForEach-Object { [pscustomobject]$_ } | Export-Csv $file -NoTypeInformation -Encoding UTF8
}

function Row([string]$variant, [double]$fps, [int]$seconds = 300) {
    [ordered]@{ When = '2026-11-28 12:00'; Log = 'x.log'; Console = 'series-x'; Res = '1440'; Dlss = 'quality'; FrameGen = '2'; Cores = 'layer'
        Workers = ''; Room = ''; GameSeconds = $seconds; FpsMedian = $fps; FpsLow = $fps - 3; Stalls = 2; MinCommitMB = ''; OutOfMemory = 0; Ended = 'closed'
        Variant = $variant; CommitStartGB = 33; MinCommitFreeGB = 12; PeakGameGB = 20 }
}

try {
    Describe 'the scripts' {
        It 'parse, and are ASCII only (Windows PowerShell 5.1 reads them as ANSI)' {
            foreach ($f in $launcher, $watcher) {
                $errors = $null
                [void][Management.Automation.Language.Parser]::ParseFile($f, [ref]$null, [ref]$errors)
                $errors.Count | Should Be 0
                ([regex]::Matches([IO.File]::ReadAllText($f), '[^\x00-\x7F]')).Count | Should Be 0
            }
        }
    }

    Describe '-Summary' {
        It 'calls a run with out-of-memory errors and a crash record a crash' {
            $log = New-Log 'victory-nvidia-play-20261128-120000-4196.log' @(33.3, 33.3, 400, 33.3) @('2026-11-28T12:00:05.0Z  WARN victory_gpu::host: no shared buffer error=Not enough memory (0x8007000E) size=4194304')
            Set-Content (Join-Path $home_ 'data\7952987A\crashes.log') @('unix time 1795886387, process 4196', 'VIctory: host GPU failure: out of memory') -Encoding ASCII
            $out = Invoke-Launcher @('-Summary', '-Log', $log)
            $out | Should Match 'it crashed'
            $out | Should Match 'host GPU failure'
            $out | Should Match '1 out-of-memory errors'
            $out | Should Match '1 s under 10 fps'
        }
        It 'leaves menus out and calls a run with its closing line closed' {
            $log = New-Log 'victory-nvidia-play-20261128-120000-77.log' @(2.0, 2.0, 33.3, 33.3, 33.3) @('2026-11-28T12:00:09.0Z  INFO victory_hle::modules::lifecycle: title suspended; ending the title')
            $out = Invoke-Launcher @('-Summary', '-Log', $log)
            $out | Should Match 'it was closed'
            $out | Should Match 'of it 3 s in the game'
            $out | Should Match 'median 30\.0 fps'
        }
    }

    Describe '-Compare' {
        It 'gives a verdict with three long runs a side, and ignores untagged and short runs' {
            New-Runs @((Row 'cores=layer' 30), (Row 'cores=layer' 29.8), (Row 'cores=layer' 30.2), (Row 'cores=pcores' 33), (Row 'cores=pcores' 32.8), (Row 'cores=pcores' 33.1), (Row 'cores=pcores' 5 20), (Row '' 10))
            $out = Invoke-Launcher @('-Compare')
            $out | Should Match 'cores=pcores vs cores=layer: \+10\.0 % median fps'
            $out | Should Not Match 'not enough runs'
            $out | Should Match 'took up to 21\.0 GB of commit'
        }
        It 'calls a difference under 3 % noise' {
            New-Runs @((Row 'room=80' 30), (Row 'room=80' 30), (Row 'room=80' 30), (Row 'room=84' 30.5), (Row 'room=84' 30.5), (Row 'room=84' 30.5))
            (Invoke-Launcher @('-Compare')) | Should Match 'no clear winner'
        }
        It 'asks for more runs below three a side' {
            New-Runs @((Row 'cores=layer' 30), (Row 'cores=pcores' 33))
            (Invoke-Launcher @('-Compare')) | Should Match 'not enough runs yet'
        }
    }

    Describe '-Check' {
        It 'passes -Set values with commas whole, and splits only before another VICTORY_ name' {
            $out = Invoke-Launcher @('-Check', '-Set', 'VICTORY_LEAVE_OUT=aa,bb,VICTORY_AMBIENT=0')
            $out | Should Match '--set VICTORY_LEAVE_OUT=aa,bb --set VICTORY_AMBIENT=0'
        }
        It 'starts nothing' {
            $before = @(Get-ChildItem (Join-Path $home_ 'logs') -Filter 'victory-nvidia-play-*.log').Count
            [void](Invoke-Launcher @('-Check'))
            @(Get-ChildItem (Join-Path $home_ 'logs') -Filter 'victory-nvidia-play-*.log').Count | Should Be $before
        }
    }

    Describe 'the F1 menu''s saved choices' {
        $menuFile = Join-Path $home_ 'victory-settings.txt'
        It 'names frame generation turned off there, and keeps no texture room for it' {
            try {
                Set-Content $menuFile @('# Saved by the F1 menu', 'VICTORY_MENU_FRAMEGEN=0', 'VICTORY_MENU_DLSS=quality', 'VICTORY_MENU_FG_TYPE=dlss', 'VICTORY_PANEL=1') -Encoding ASCII
                $out = Invoke-Launcher @('-Check', '-FrameGen', '2', '-Dlss', 'quality')
                $out | Should Match "saved in the F1 menu, used instead of this start's options: frame generation off \(this start: 2x\)"
                # The same as the option (DLSS), or of no effect with frame generation off (its type): not named.
                $out | Should Not Match 'DLSS quality \(this start'
                $out | Should Not Match 'frame generation type'
                $out | Should Match 'no VICTORY_TEXTURE_ROOM_PERCENT: frame generation will not run'
                $out | Should Not Match 'VICTORY_TEXTURE_ROOM_PERCENT='
                # -Try room has nothing to compare without frame generation.
                (Invoke-Launcher @('-Check', '-FrameGen', '2', '-Dlss', 'quality', '-Try', 'room')) | Should Match '-Try room: needs frame generation on'
            } finally { Remove-Item $menuFile -ErrorAction SilentlyContinue }
        }
        It 'names a count, a frame cap and a DLSS mode saved there, and leaves out what is not a valid choice' {
            try {
                Set-Content $menuFile @('VICTORY_MENU_FRAMEGEN=3', 'VICTORY_MENU_FPS=60', 'VICTORY_MENU_DLSS=balanced', 'VICTORY_MENU_RES=nonsense', 'VICTORY_MENU_FG_TYPE=fsr', 'VICTORY_PIPELINE_WORKERS=6') -Encoding ASCII
                $out = Invoke-Launcher @('-Check', '-FrameGen', '2', '-Dlss', 'quality', '-Set', 'VICTORY_PIPELINE_WORKERS=3')
                $out | Should Match 'frame generation 3x \(this start: 2x\)'
                $out | Should Match 'frame cap 60 \(this start: 1000\)'
                $out | Should Match 'DLSS balanced \(this start: quality\)'
                $out | Should Match 'frame generation type fsr \(this start: auto\)'
                $out | Should Not Match 'resolution nonsense'
                # A switch of its own in the menu's file, set again by this start: this start's wins, and it says so.
                $out | Should Match 'VICTORY_PIPELINE_WORKERS \(saved 6, this start 3\)'
            } finally { Remove-Item $menuFile -ErrorAction SilentlyContinue }
        }
        It 'turns frame generation off for a saved value outside 1 to 6, and keeps the count for an older file''s 1' {
            try {
                Set-Content $menuFile 'VICTORY_MENU_FRAMEGEN=7' -Encoding ASCII
                (Invoke-Launcher @('-Check', '-FrameGen', '4', '-Dlss', 'quality')) | Should Match 'frame generation off \(this start: 4x\)'
                Set-Content $menuFile 'VICTORY_MENU_FRAMEGEN=1' -Encoding ASCII
                $out = Invoke-Launcher @('-Check', '-FrameGen', '4', '-Dlss', 'quality')
                $out | Should Not Match 'saved in the F1 menu'
                Set-Content $menuFile 'VICTORY_MENU_DLSS=off' -Encoding ASCII
                (Invoke-Launcher @('-Check', '-FrameGen', '2', '-Dlss', 'quality')) | Should Match 'DLSS off \(this start: quality\); frame generation off \(this start: 2x\)'
            } finally { Remove-Item $menuFile -ErrorAction SilentlyContinue }
        }
        It 'takes the Series S picture''s DLSS mode, and ultra performance only from a victory.exe that has it' {
            try {
                Set-Content $menuFile @('VICTORY_MENU_CONSOLE=series-s', 'VICTORY_MENU_S_RES=540') -Encoding ASCII
                $out = Invoke-Launcher @('-Check', '-Dlss', 'quality', '-NoFrameGen')
                $out | Should Match 'console series-s \(this start: series-x\); DLSS performance \(this start: quality\)'
                # The stand-in is like the 2026-11-28 release: no ultra performance, no 360-line picture.
                Set-Content $menuFile @('VICTORY_MENU_DLSS=ultraperformance', 'VICTORY_MENU_CONSOLE=series-s', 'VICTORY_MENU_S_RES=360') -Encoding ASCII
                $out = Invoke-Launcher @('-Check', '-Dlss', 'quality', '-NoFrameGen')
                $out | Should Not Match 'ultraperformance \(this start'
                $out | Should Not Match 'DLSS \w+ \(this start'
            } finally { Remove-Item $menuFile -ErrorAction SilentlyContinue }
        }
        It 'gives the right cause for no texture room, and says nothing of it when -Set gives one' {
            (Invoke-Launcher @('-Check', '-FrameGen', '2', '-Dlss', 'off')) | Should Match 'frame generation will not run \(DLSS is off on this start\)'
            try {
                Set-Content $menuFile 'VICTORY_MENU_FRAMEGEN=0' -Encoding ASCII
                $out = Invoke-Launcher @('-Check', '-FrameGen', '2', '-Dlss', 'quality', '-Set', 'VICTORY_TEXTURE_ROOM_PERCENT=85')
                $out | Should Not Match 'no VICTORY_TEXTURE_ROOM_PERCENT'
                $out | Should Match '--set VICTORY_TEXTURE_ROOM_PERCENT=85'
            } finally { Remove-Item $menuFile -ErrorAction SilentlyContinue }
        }
    }

    Describe 'leftover victory.exe processes' {
        It 'calls a warm worker whose parent is gone left behind, and one whose parent runs work in progress' {
            $env:VICTORY_HOME = $home_; $env:FAKE_PLAY_SECONDS = '40'
            # An orphan: started by a PowerShell that ends at once.
            # (WaitForExit on the PowerShell alone: Start-Process -Wait in 5.1 also waits for what it started.)
            $starter = Start-Process powershell -WindowStyle Hidden -PassThru -ArgumentList @('-NoProfile', '-Command', "Start-Process '$fake' -ArgumentList 'warm','--these','1' -WindowStyle Hidden")
            $starter.WaitForExit()
            # Not an orphan: started by this test, which is still running.
            $mine = Start-Process $fake -ArgumentList 'warm', '--these', '2' -WindowStyle Hidden -PassThru
            Start-Sleep -Seconds 2
            try {
                $orphan = Get-CimInstance Win32_Process -Filter "Name='victory.exe'" | Where-Object { $_.CommandLine -match '--these 1' } | Select-Object -First 1
                $orphan | Should Not BeNullOrEmpty
                $out = Invoke-Launcher @('-Check')
                $out | Should Match ("pid {0}, warm, [\d.]+ GB committed, its parent is gone \(left behind\)" -f $orphan.ProcessId)
                $out | Should Match ("pid {0}, warm, [\d.]+ GB committed, its parent is still running" -f $mine.Id)
                # -Yes takes the default answer, no: nothing is ended.
                (Get-Process -Id $orphan.ProcessId -ErrorAction SilentlyContinue) | Should Not BeNullOrEmpty
            } finally {
                Get-CimInstance Win32_Process -Filter "Name='victory.exe'" | Where-Object { $_.ExecutablePath -eq $fake } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
                $env:FAKE_PLAY_SECONDS = $null
            }
        }
    }

    # (Before the preload's own tests: those mark it done, then skipped, for the stand-in.)
    Describe 'the preload count' {
        It 'counts only the newest fingerprint, each pipeline once' {
            $done = Join-Path $home_ 'cache\pipelines\warm-done.txt'
            try {
                # An older build's 4 lines, then the newest one's 2 pipelines, one of them written down twice.
                Set-Content $done @('old1 a', 'old1 b', 'old1 c', 'old1 d', 'new2 a', 'new2 e', 'new2 e') -Encoding ASCII
                $out = Invoke-Launcher @('-Check', '-Preload', 'auto')
                $out | Should Match 'the newest one wrote down 2 pipelines as built'
            } finally { Remove-Item $done -ErrorAction SilentlyContinue }
        }
        It 'takes a fingerprint seen under another victory.exe or driver for none of this one' {
            $done = Join-Path $home_ 'cache\pipelines\warm-done.txt'
            $state = Join-Path $home_ 'rig-launcher.json'
            $kept = Get-Content $state -Raw
            try {
                Set-Content $done @('new2 a', 'new2 b') -Encoding ASCII
                $s = $kept | ConvertFrom-Json
                $s | Add-Member -NotePropertyName preloadPrint -NotePropertyValue 'OLDHASH|1.0|new2' -Force
                $s | ConvertTo-Json | Set-Content $state
                $out = Invoke-Launcher @('-Check', '-Preload', 'auto')
                $out | Should Match 'shader preload: not done yet for this victory.exe'
                $out | Should Not Match 'wrote down'
            } finally { Remove-Item $done -ErrorAction SilentlyContinue; Set-Content $state $kept -NoNewline }
        }
        It 'counts this start''s pipelines against the same fingerprint''s from before' {
            $done = Join-Path $home_ 'cache\pipelines\warm-done.txt'
            $env:FAKE_PLAY_SECONDS = '4'; $env:FAKE_PRELOAD_EXIT = '1'
            try {
                # The stand-in's preload writes 3 lines under 'fp'; the file's newest line before is another's.
                Set-Content $done @('fp a', 'fp b', 'zz c') -Encoding ASCII
                $out = Invoke-Launcher @('-Preload', 'yes')
                $out | Should Match 'stopped early \(ended with code 1\): 5 pipelines built so far, 3 of them this time'
            } finally { Remove-Item $done -ErrorAction SilentlyContinue; $env:FAKE_PLAY_SECONDS = $null; $env:FAKE_PRELOAD_EXIT = $null }
        }
    }

    Describe 'the shader preload' {
        It 'counts a preload that exits with 1 as stopped early, and one that exits with 0 as done' {
            $env:FAKE_PLAY_SECONDS = '8'
            $env:FAKE_PRELOAD_EXIT = '1'
            $out = Invoke-Launcher @('-Preload', 'yes')
            $out | Should Match 'shader preload stopped early \(ended with code 1\): 3 pipelines built so far'
            (Invoke-Launcher @('-Check')) | Should Match 'the newest one wrote down 3 pipelines as built'
            $env:FAKE_PRELOAD_EXIT = '0'
            $out = Invoke-Launcher @('-Preload', 'auto')
            $out | Should Match 'shader preload complete \(6 pipelines built in all\)'
            (Invoke-Launcher @('-Check')) | Should Match 'shaders already preloaded'
            $env:FAKE_PRELOAD_EXIT = $null
        }
        It 'does not ask again after skip for this version' {
            $state = Join-Path $home_ 'rig-launcher.json'
            $s = Get-Content $state -Raw | ConvertFrom-Json
            $key = $s.preloaded
            $s.PSObject.Properties.Remove('preloaded')
            $s | Add-Member -NotePropertyName preloadSkip -NotePropertyValue $key -Force
            $s | ConvertTo-Json | Set-Content $state
            $out = Invoke-Launcher @('-Check')
            $out | Should Match 'shader preload skipped for this victory.exe and driver'
            $out | Should Not Match '--preload'
        }
        It 'records the run with its memory columns, keeping older rows' {
            New-Runs @((Row '' 29))
            $env:FAKE_PLAY_SECONDS = '12'
            [void](Invoke-Launcher @('-Preload', 'no', '-Try', 'cores'))
            $rows = @(Import-Csv (Join-Path $home_ 'rig-runs.csv'))
            $rows.Count | Should Be 2
            $rows[1].Variant | Should Match '^cores=(layer|pcores)$'
            $rows[1].GameSeconds | Should Be '90'
            $rows[1].CommitStartGB | Should Not BeNullOrEmpty
            $rows[1].PeakGameGB | Should Not BeNullOrEmpty
            $env:FAKE_PLAY_SECONDS = $null
        }
    }

    Describe 'watch-rig.ps1' {
        It 'reports the end of a run from its log, bounded' {
            Remove-Item (Join-Path $home_ 'logs\*') -Force
            $env:VICTORY_HOME = $home_; $env:FAKE_PLAY_SECONDS = '6'
            $play = Start-Process $fake -ArgumentList 'play', 'x' -WindowStyle Hidden -PassThru
            $out = & powershell -NoProfile -ExecutionPolicy Bypass -File $watcher -ReportEvery 3 -MaxMinutes 2 2>&1 | ForEach-Object { "$_" }
            $text = $out -join "`n"
            $text | Should Match 'victory.exe started'
            $text | Should Match 'GAME ENDED, closed normally'
            $text | Should Match '90 s in game, rendered fps median 30\.0'
            $env:FAKE_PLAY_SECONDS = $null
        }
    }
} finally {
    Get-CimInstance Win32_Process -Filter "Name='victory.exe'" | Where-Object { $_.ExecutablePath -eq $fake } | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }
    $env:VICTORY_HOME = $null
    Remove-Item -Recurse -Force $root -ErrorAction SilentlyContinue
}
