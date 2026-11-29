# Launcher, downloads and startup diagnostics.
play-preload-explanation = Preloading shaders: every shader of the title is translated, then the pipelines the game
    made in earlier runs are built, and those it needs while loading are stored where it loads
    them from at the start, so it does not stop to make them while you play.
    This takes a while, and possibly a long time, depending on your hardware (CPU above all).
    What is done is kept: stopped (close this window), the next preload goes on from there.
    A later update of this build, or a new graphics driver, may need a new preload.
play-clearing-shader-cache = Clearing the shader cache in { $cache_dir } ...
play-clear-cache-error = clearing the shader cache in { $cache_dir } (is the game still running?)
play-cache-cleared = Shader cache cleared: { $mb } MB freed. Shaders are made again as you play, or all at once with a preload.
play-preload-complete = Shaders preloaded in { $minutes } min. Starting the game.
play-preload-stopped = The preload stopped ({ $s }) after { $minutes } min; what it did is kept. Starting the game.
play-preload-start-error = The preload did not start ({ $e }). Starting the game.
play-no-localappdata = no %LOCALAPPDATA% to keep settings and logs in
play-create-logs = creating { $logs }
play-create-download-dir = creating { $to }
play-write-download-script = writing { $script }
play-dlss-download-error = NVIDIA's files did not arrive (see above); the title runs without DLSS and frame generation
play-dlss-menu-download = DLSS was picked in the F1 menu: fetching NVIDIA's DLSS and frame generation files from
    github.com/NVIDIA-RTX/Streamline (NVIDIA's own, under NVIDIA's licences; about 70 MB, once).
play-dlss-unavailable = No NVIDIA files: running without DLSS and frame generation (`victory get-dlss` fetches them).
play-dlss-missing = NVIDIA's DLSS and frame generation files are not on this PC yet. They are NVIDIA's own,
    under NVIDIA's licences, and come from github.com/NVIDIA-RTX/Streamline (about 70 MB, once).
play-dlss-skipped = Not downloaded. `victory get-dlss` does it later; the title runs with its own upscaling.
play-fsr-download-error = AMD's files did not arrive (see above); the title runs without FSR 3 frame generation
play-fsr-unavailable = No AMD FSR 3 files: frame generation stays off on this card (`victory get-fsr` fetches them).
play-fsr-missing = FSR 3 frame generation is chosen, and AMD's files for it are not on this PC yet.
play-fsr-for-card = This card ({ $card }) has no DLSS frame generation (it needs an RTX 40 or later), but AMD's
    FSR 3 frame generation runs on it (2x). AMD's files for it are not on this PC yet.
play-fsr-download-source = They are AMD's own, under AMD's licence, and come from github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK
    (about 30 MB, once).
play-download-files-prompt = Download them now? [Y/n]{ " " }
play-fsr-skipped = Not downloaded. `victory get-fsr` does it later; the title runs without frame generation.
play-mfg-download-error = MFG Unlocker did not arrive (see above); the game runs without it
play-mfg-enable = Turn it on in the game: F1, MFG UNLOCKER, ON (or `victory play --set VICTORY_MFG_UNLOCKER=1`).
play-mfg-explanation = This card ({ $card }) runs DLSS, but NVIDIA's DLSS frame generation only on RTX 40 and later.
    MFG Unlocker, someone else's mod (github.com/dashdogy/MFG-Unlocker, MIT licence, about 5 MB),
    unlocks it on RTX 20 and 30 cards. NVIDIA does not support that, and it was not tested with
    this game. On, it is downloaded now and loaded by victory.exe at every start with DLSS frame
    generation on or ready; F1, MFG UNLOCKER turns it off again. Off, the game uses AMD's FSR 3
    frame generation (2x) on this card.
play-mfg-prompt = Turn MFG Unlocker on? [y/N]{ " " }
play-mfg-skipped = Left off. F1, MFG UNLOCKER turns it on later.
play-mfg-save-error = Could not save the choice ({ $e }); on for this start only.
play-mfg-download = MFG UNLOCKER is on and not on this PC yet: downloading it.
play-mfg-loaded = MFG Unlocker loaded ({ $dll }). Backspace opens its menu.
play-mfg-load-error = MFG Unlocker did not load (Windows error { $code }): running without it.
play-mfg-inactive = MFG Unlocker is on but not loaded: this start has no DLSS frame generation (off, or
    AMD's FSR 3 picked), the one thing it unlocks. A start with it on or ready loads it.
play-mod-loaded = Mod { $name } loaded ({ $dll }).
play-mod-load-error = Mod { $name } did not load (Windows error { $code }): running without it.
play-create-runtime-dir = creating { $to } (beside victory.exe)
play-starting-windows-powershell = starting Windows PowerShell
play-d3d12-download-error = Microsoft's Direct3D 12 runtime did not arrive (see above)
play-card-qualifier = { " " }on { $c }
play-d3d12-windows-10-shader-model = This PC's Direct3D 12 runs shader model { $major }.{ $minor }{ $on }, and the game's translated shaders need 6.6.
    Windows 10's own Direct3D 12 stops at 6.5; Microsoft's newer runtime (the D3D12 Agility SDK)
    runs 6.6.
play-d3d12-windows-10-root-signature = This is Windows 10: its own Direct3D 12 refuses root signatures the game's translated shaders
    need, and the game would close at the start. Microsoft's newer runtime (the D3D12 Agility SDK)
    takes them.
play-d3d12-device-unavailable = No Direct3D 12 device could be made with this PC's own runtime, and the game's translated
    shaders need shader model 6.6. Microsoft's newer runtime (the D3D12 Agility SDK) runs 6.6.
play-d3d12-download-source = It is Microsoft's own, under Microsoft's licence, from nuget.org (about 22 MB, once),
    and goes into { $to }.
play-d3d12-download-prompt = Download it now? [Y/n]{ " " }
play-d3d12-ready = Shader model { $major }.{ $minor } with Microsoft's runtime. Starting the game.
play-d3d12-gpu-model = With Microsoft's runtime the GPU{ $on } still runs shader model { $major }.{ $minor }.
play-d3d12-device-error = With Microsoft's runtime still no Direct3D 12 device could be made.
play-d3d12-fallback = Starting with Windows 10's own Direct3D 12: the game may close at the start.
    `victory get-d3d12` fetches Microsoft's newer runtime later.
play-d3d12-model-too-old = this PC's Direct3D 12 runs shader model { $major }.{ $minor }{ $on }, and the game needs 6.6: every shader would be refused and the game would close at once. { $advice }
play-d3d12-install-advice = `victory get-d3d12` fetches Microsoft's newer runtime into D3D12 beside victory.exe; or use Windows 11
play-d3d12-update-windows-10 = Microsoft's newer runtime is in place (D3D12 beside victory.exe), and this Windows 10 (build { $build }) did not take it. Windows 10 loads it from version 1909 with its updates (build 18363.1350, or 19041.789 for 2004 and 20H2; 1809 and LTSC 2019 not at all): update Windows (Windows Update), or the graphics driver
play-d3d12-update-driver = Microsoft's newer runtime is in place (D3D12 beside victory.exe), so it is the graphics driver: update it, or use Windows 11
play-no-page-file = no page file
play-page-file-at-most-gb = a page file of at most { $mb } GB
play-memory-warning = Windows can give programs at most { $total_gb } GB of memory on this PC: { $ram_gb } GB of RAM and { $file }.
    While the game runs it can take about 48 GB; when Windows runs out, the game stops, often with "Failed to allocate".
    Fix: Start, type "View advanced system settings", then Performance: Settings, Advanced, Virtual memory: Change.
    Tick "Automatically manage paging file size for all drives" (or set a maximum of at least { $needed_mb } MB),
    then restart Windows.
play-current-exe = this program's own path
play-game-not-found = no { $GAME } beside this program ({ $here }): put the program into your own dump's folder, or name the title's executable (`victory play <path to { $GAME }>`)
play-file-not-found = no { $exe }
play-create-home = creating { $home }
play-mouse-keyboard-enabled = mouse/keyboard on: keys and sensitivity in { $file }
play-first-start-preload = First start of this version of victory.exe: every shader is made before the game starts,
    once (this takes a while, and a new version's first run otherwise stays at about 14 fps).
play-dll-proxies = Beside this program, loaded in its place by Windows: { $modules } (a mod, e.g. MFG Unlocker).
play-fsr-without-dlss = FRAME GEN OFF: DLSS IS OFF (FSR 3 NEEDS DLSS'S UPSCALING)
play-series-s-without-dlss = SERIES S PICTURE SET BACK TO 1280X720: OTHER SIZES NEED DLSS
play-write-log = writing { $log }
play-log = Log: { $log }
play-keep-ram = Memory: at least { $gb } GB of the game's memory is kept in RAM (VICTORY_KEEP_RAM_GB).
play-keep-ram-error = Memory: Windows refused to keep { $gb } GB in RAM (error { $error }); running without it.
play-press-enter-close-window = Press Enter to close this window.

warm-read-file = reading { $path }
warm-create-dir = creating { $path }
warm-shared-used-only = VICTORY_WARM_SHARED applies to `warm --used` only: this warm keeps the driver's cache, as before
warm-shared-library-missing = VICTORY_WARM_SHARED: no { $file } in { $path }, earlier marks do not count
warm-plan = { $known } pipelines known, { $cached } made before ({ $fingerprint }, on { $card }), { $bad } bad; { $pending } to make, { $jobs } processes
warm-progress = { $done } of { $total }, { $seconds } s
warm-pipeline-error = pipeline { $index } { $key }: { $error }
warm-summary = { $done } made in { $seconds } s ({ $refused } have no host pipeline, { $crashed } ended their process); ms each: median { $median }, p90 { $p90 }, p99 { $p99 }, most { $max }, sum { $sum } s
warm-shared-library-plan = host pipeline library: making { $total } pipelines on { $threads } threads
warm-shared-library-summary = host pipeline library: { $done } of { $total } stored and marked, { $seconds } s
warm-library-plan = into the pipeline library: { $total } pipelines (loading and slow ones), { $threads } threads
warm-library-progress = { $done } of { $total } in the library, { $seconds } s
warm-library-summary = { $done } of { $total } in the pipeline library in { $seconds } s

translate-precompile-progress = { $shaders } shaders in the cache, file { $file } of { $files } ({ $file_percent } %, { $byte_percent } % of bytes), { $seconds } s
translate-precompile-summary = { $done } shaders in the cache, { $failed } do not translate, { $seconds } s
translate-precompile-error = { $count }  { $reason }  (e.g. { $hash })

steam-directory-error = Cannot tell which folder this program is in.
steam-script-missing = No { $script } beside this program ({ $path }).
steam-starting = Starting { $script } with { $shell }
steam-arguments = arguments: { $arguments }
steam-powershell-error = Windows PowerShell could not be started: { $error }
steam-arguments-required = No arguments: the script needs the title's executable.
steam-launch-options = Put this line into Steam's launch options for this game (right-click the game,
    Properties, Launch Options):
steam-argument-file = or write it into { $path } beside this program.
steam-script-options = The script's own options work too (-FrameGen, -SeriesS, -Dlss balanced, -Fps 60, ...).
steam-script-documentation = See the top of { $path } for the available options.

translate-no-hashes = no 16-digit shader hash in { $path }
translate-containers = containers   { $count } ({ $duplicates } duplicates skipped)
translate-programs = programs     { $translated } translated of { $count } ({ $instructions } IR instructions)
translate-structured = structured   { $done } of { $total } ({ $vector } vector instructions, { $guarded } guarded, { $opaque } on opaque masks; branches { $lanes } per lane, { $uniform } uniform)
translate-resources = resources    { $done } of { $total } tracked (descriptors { $loaded } loaded, { $built } built, { $constant } constant; { $scalar } scalar accesses; { $dynamic } with a computed term)
translate-used-resources = used-resource entries { $used }: { $untraced } not traced { $untraced_resources }; { $unlisted } traced parameters not listed
translate-io = I/O          { $done } of { $total } vertex and pixel programs raised ({ $interpolated } interpolations, { $vertex } vertex values; exports { $exports }, { $f16 } still f16 pairs)
translate-dxil-graphics = DXIL         { $emitted } emitted of { $total } vertex and pixel programs; { $validated } validated, { $pipelines } pipelines
translate-dxil-compute = Compute: { $emitted } emitted of { $total } compute programs; { $validated } validated, { $pipelines } pipelines
translate-dxil-mesh = Mesh: { $emitted } emitted of { $total } mesh programs; { $validated } validated, { $pipelines } pipelines
translate-validator = validator    { $path }
translate-pair = pair { $vertex } + { $pixel }: { $result }
translate-pipeline-created = pipeline created
translate-not-emitted = not emitted
translate-warm-progress = warm-up      { $done } shaders so far, { $seconds } s
translate-warm-all = all
translate-warm-time-limit = { " " }(stopped at the time limit)
translate-warm-summary = warm-up      { $asked } hashes asked, { $found } found: { $translated } translated now, { $cached } in the cache already, { $failed } do not translate; { $seconds } s on { $threads } threads{ $stopped }
