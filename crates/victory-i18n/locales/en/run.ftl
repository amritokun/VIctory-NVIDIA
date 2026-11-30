run-run-bound-name-hle-host-title-missing = bound          { $name }: { $value1 } hle, { $value2 } host, { $value3 } title, { $value4 } missing
run-run-build-hash = build          { $value1 } ({ $hash })
run-run-build-unknown-hash = build          unknown ({ $hash })
run-run-console = console        { $value1 }
run-run-display-the-full-size-scene-was-not = display        the full-size scene was not patched in: { $e }
run-run-display-the-power-plan-s-own-screen = display        the power plan's own screen timeout (VICTORY_KEEP_AWAKE=0)
run-run-display-the-renderer-was-not-patched-e = display        the renderer was not patched: { $e }
run-run-display-the-screen-could-not-be-held = display        the screen could not be held on: the power plan's timeouts apply
run-run-display-the-screen-stays-on-while-the = display        the screen stays on while the title runs
run-run-display-the-title-s-output-scene-at = display        the title's output, scene at { $value1 } of it through its FidelityFX path ({ $value2 })
run-run-display-the-title-s-output-scene-at-2 = display        the title's output, scene at its full size through the title's own temporal pass (no upscaler)
run-run-display-the-title-s-own-temporal-pass = display        the title's own temporal pass (renderer 6), not its FidelityFX path (VICTORY_RENDERER_TEMPORAL=1)
run-run-display-victory-render-1080p-is-left-out = display        VICTORY_RENDER_1080P is left out: VICTORY_DLSS_MODE sets the scene's size
run-run-display-x-sdr-scene-rw-x-rh = display        { $value1 }x{ $value2 } SDR, scene { $rw }x{ $rh } through the title's FidelityFX path ({ $value3 })
run-run-display-x-sdr-scene-w-x-h = display        { $value1 }x{ $value2 } SDR, scene { $w }x{ $h }
run-run-frame-rate-could-not-patch-all-title = frame rate: could not patch all title-rate sites for { $from }={ $ms } ms
run-run-frame-rate-invalid-victory-title-fps-with = frame rate: invalid VICTORY_TITLE_FPS with { $from }={ $ms } ms
run-run-frame-rate-our-clock-ms-ms-from = frame rate: our clock { $ms } ms ({ $from }); the title's rate { $rate } ({ $value1 } reads patched; it asks for { $value2 } us at 60 Hz)
run-run-frame-rate-our-clock-ms-ms-from-2 = frame rate: our clock { $ms } ms ({ $from }); the title's own rate left as it is
run-run-heap-hooks-off-for-this-executable-why = heap hooks: off for this executable: { $why }
run-run-heap-hooks-places-of-the-title-s = heap hooks: { $value1 } places of the title's stores into its view heap hooked
run-run-mapped-at-x-preferred-x = mapped at      { $value1 } (preferred { $value2 })
run-run-memory-render-target-heap-mb-stock-2199 = memory         render-target heap { $value1 } MB (stock 2199 MB)
run-run-memory-scene-pool-mb-stock-710-mb = memory         scene pool { $value1 } MB (stock 710 MB), its array of units in a new section at +{ $array }
run-run-memory-the-render-target-heap-was-not = memory         the render-target heap was not made bigger: { $e }
run-run-memory-the-scene-pool-was-not-made = memory         the scene pool was not made bigger: { $e }
run-run-missing = { "\u0020\u0020" }missing      { $value1 }!{ $value2 }
run-run-missing-dlls-message = missing dlls   { $message }
run-run-missing-files-message = missing files  { $message }
run-run-not-executing-pass-execute-to-start-the = not executing (pass --execute to start the title)
run-run-package-files-is-size-bytes-not-as = package files  { $value1 } is { $size } bytes, not { $value2 } as in a copy that runs: if the title stops while loading, check this file
run-run-prompts-gamepad-pictures-keyboard-prompts-require-a = prompts        gamepad pictures: keyboard prompts require a known build
run-run-prompts-gamepad-pictures-keyboard-prompts-use-the = prompts        gamepad pictures: keyboard prompts use the stock Victory bindings
run-run-prompts-gamepad-pictures-refused = prompts        gamepad pictures: { $refused }
run-run-prompts-keyboard-keys-hook-placed = prompts        keyboard keys: hook placed
run-run-title-08x-storage-mb = title          { $value1 }, storage { $value2 } ({ $value3 } MB)
run-run-title-dll-name-at-x = title dll      { $name } at { $value1 }
run-run-title-exited-with-code = title exited with { $code }
run-run-title-patch-none-the-title-s-fidelityfx = title patch    none: the title's FidelityFX path is asked for, its choice of upscaler is left to it
run-run-title-patch-rva-x-name = title patch    +{ $rva } { $name }: { $value1 } -> { $value2 }
run-run-upscaling-dlss-frame-generation = upscaling      DLSS { $value1 }, frame generation { $value2 }{ $value3 }
run-run-upscaling-needs-a-scene-the-size-of = upscaling      { $value1 } needs a scene the size of the output, which the title has no room for here (only Series X with the 1440p output): { $value2 } instead
run-run-upscaling-no-dlaa-on-series-s-its = upscaling      no DLAA on Series S: its 1920x1080 scene stops the game at the start; the game's 1280x720 (quality) instead
run-run-upscaling-pc-fidelityfx-experimental-fsr-4-frame = upscaling      PC FidelityFX; experimental FSR 4 frame generation { $value1 }
run-run-upscaling-the-title-s-fidelityfx-path-was = upscaling      the title's FidelityFX path was not patched in: { $e }
run-run-upscaling-the-title-s-own-fidelityfx-at = upscaling      the title's own FidelityFX at the { $value1 } scale (VICTORY_FSR_PATH=1)
run-run-upscaling-why = upscaling      { $why }
run-run-victory-victory-capture-is-set-but-this = VIctory: VICTORY_CAPTURE is set, but this build has no diagnostics feature: nothing is captured
run-saves-status = saves          { $status }
run-save-import-applied = save imported (the save it replaced was zipped to { $backup })
run-save-import-failed = the save import failed ({ $error })
run-gamepad-prompts = prompts        gamepad pictures: CONTROLS is not KEYBOARD and MOUSE AND KEYBOARD is off
run-title-timers = VIctory: the title's timers at { $elapsed } ms: frame_us { $frameUs } limiter { $limiter } frames { $frames }; timers (time ms, frames, step s, step ms): { $timers }
run-watchdog-not-found = VIctory: the title's watchdog was not found where it is in the image this was made for: left alone
run-watchdog-disabled = VIctory: the title's 30 s watchdog is told to quit, so a long stall is not ended as a crash at +0x23cf683 (VICTORY_TITLE_WATCHDOG=1: left alone)
run-watchdog-disable-failed = VIctory: the title's watchdog could not be told to quit: { $error }
run-title-loaded-dll = title dll      { $name } at { $address } (loaded by the title)
