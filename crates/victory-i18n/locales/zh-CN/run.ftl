run-run-bound-name-hle-host-title-missing = 导入绑定    { $name }：HLE { $value1 } 项，系统 { $value2 } 项，游戏 { $value3 } 项，缺失 { $value4 } 项
run-run-build-hash = 游戏版本    { $value1 }（{ $hash }）
run-run-build-unknown-hash = 游戏版本    未知（{ $hash }）
run-run-console = 主机配置    { $value1 }
run-run-display-the-full-size-scene-was-not = 显示        无法应用原生分辨率场景补丁：{ $e }
run-run-display-the-power-plan-s-own-screen = 显示        使用电源计划的屏幕超时设置（VICTORY_KEEP_AWAKE=0）
run-run-display-the-renderer-was-not-patched-e = 显示        无法应用渲染补丁：{ $e }
run-run-display-the-screen-could-not-be-held = 显示        无法保持屏幕常亮，将使用电源计划的超时设置
run-run-display-the-screen-stays-on-while-the = 显示        游戏运行时保持屏幕常亮
run-run-display-the-title-s-output-scene-at = 显示        游戏内置 FidelityFX 路径，场景缩放比例 { $value1 }（{ $value2 }）
run-run-display-the-title-s-output-scene-at-2 = 显示        游戏以输出分辨率渲染场景，使用游戏内置时域渲染（超分辨率关闭）
run-run-display-the-title-s-own-temporal-pass = 显示        使用游戏内置时域渲染（渲染器 6，VICTORY_RENDERER_TEMPORAL=1）
run-run-display-victory-render-1080p-is-left-out = 显示        已忽略 VICTORY_RENDER_1080P，场景分辨率由 VICTORY_DLSS_MODE 决定。
run-run-display-x-sdr-scene-rw-x-rh = 显示        { $value1 }×{ $value2 } SDR，游戏内置 FidelityFX 路径（{ $value3 }），场景分辨率 { $rw }×{ $rh }
run-run-display-x-sdr-scene-w-x-h = 显示        { $value1 }×{ $value2 } SDR，场景分辨率 { $w }×{ $h }
run-run-frame-rate-could-not-patch-all-title = 帧率：无法为 { $from }={ $ms } ms 修补所有游戏帧率位置
run-run-frame-rate-invalid-victory-title-fps-with = 帧率：VICTORY_TITLE_FPS 无效（{ $from }={ $ms } ms）
run-run-frame-rate-our-clock-ms-ms-from = 帧率：VIctory 时钟 { $ms } ms（{ $from }），游戏帧率 { $rate }（已修补 { $value1 } 处读取位置，60 Hz 下间隔为 { $value2 } μs）
run-run-frame-rate-our-clock-ms-ms-from-2 = 帧率：VIctory 时钟 { $ms } ms（{ $from }），沿用游戏帧率
run-run-heap-hooks-off-for-this-executable-why = 堆挂钩：已为此可执行文件关闭：{ $why }
run-run-heap-hooks-places-of-the-title-s = 堆挂钩：已挂钩游戏写入视图堆的 { $value1 } 处位置
run-run-mapped-at-x-preferred-x = 映射地址    { $value1 }（首选 { $value2 }）
run-run-memory-render-target-heap-mb-stock-2199 = 内存        渲染目标堆 { $value1 } MB（默认 2199 MB）
run-run-memory-scene-pool-mb-stock-710-mb = 内存        场景内存池 { $value1 } MB（默认 710 MB），单元数组位于新节 +{ $array }
run-run-memory-the-render-target-heap-was-not = 内存        无法扩大渲染目标堆：{ $e }
run-run-memory-the-scene-pool-was-not-made = 内存        无法扩大场景内存池：{ $e }
run-run-missing = { "\u0020\u0020" }缺少      { $value1 }!{ $value2 }
run-run-missing-dlls-message = 缺少 DLL    { $message }
run-run-missing-files-message = 缺少文件    { $message }
run-run-not-executing-pass-execute-to-start-the = 已停止在加载阶段（使用 --execute 启动游戏）
run-run-package-files-is-size-bytes-not-as = 游戏文件    { $value1 } 的大小为 { $size } 字节，可运行版本中的大小为 { $value2 } 字节。若游戏卡在加载界面，请检查此文件。
run-run-prompts-gamepad-pictures-keyboard-prompts-require-a = 按键提示    使用手柄图标，键盘提示仅支持已识别的游戏版本
run-run-prompts-gamepad-pictures-keyboard-prompts-use-the = 按键提示    使用手柄图标，键盘提示需要使用默认的 VIctory 键位
run-run-prompts-gamepad-pictures-refused = 按键提示    使用手柄图标：{ $refused }
run-run-prompts-keyboard-keys-hook-placed = 按键提示    已启用键盘图标
run-run-title-08x-storage-mb = 游戏        { $value1 }，存储目录 { $value2 }（{ $value3 } MB）
run-run-title-dll-name-at-x = 游戏 DLL    { $name }，地址 { $value1 }
run-run-title-exited-with-code = 游戏已退出，退出代码 { $code }
run-run-title-patch-none-the-title-s-fidelityfx = 游戏补丁    已按设置使用游戏内置 FidelityFX 路径，超分辨率由游戏选择
run-run-title-patch-rva-x-name = 游戏补丁    +{ $rva } { $name }：{ $value1 } → { $value2 }
run-run-upscaling-dlss-frame-generation = 超分辨率    DLSS：{ $value1 }，DLSS 帧生成：{ $value2 }{ $value3 }
run-run-upscaling-needs-a-scene-the-size-of = 超分辨率    { $value1 } 需要以输出分辨率渲染场景，游戏仅在 Series X 的 1440p 输出模式下支持，因此改用 { $value2 }。
run-run-upscaling-no-dlaa-on-series-s-its = 超分辨率    Series S 的 1920×1080 场景会导致游戏启动时退出，已从 DLAA 切换至 1280×720（质量模式）。
run-run-upscaling-pc-fidelityfx-experimental-fsr-4-frame = 超分辨率    PC FidelityFX，实验性 FSR 4 帧生成：{ $value1 }
run-run-upscaling-the-title-s-fidelityfx-path-was = 超分辨率    无法启用游戏内置 FidelityFX 路径：{ $e }
run-run-upscaling-the-title-s-own-fidelityfx-at = 超分辨率    游戏内置 FidelityFX，模式 { $value1 }（VICTORY_FSR_PATH=1）
run-run-upscaling-why = 超分辨率    { $why }
run-run-victory-victory-capture-is-set-but-this = VIctory：当前构建缺少诊断功能，已忽略 VICTORY_CAPTURE。
run-saves-status = 存档　{ $status }
run-save-import-applied = 已导入存档，原存档已备份到 { $backup }
run-save-import-failed = 导入存档失败（{ $error }）
run-gamepad-prompts = 按键提示　显示手柄图标。操控未选键盘，键鼠模式已关闭。
run-title-timers = VIctory：{ $elapsed } ms 时的游戏计时。帧间隔 { $frameUs } µs，限帧状态 { $limiter }，帧数 { $frames }。计时器（时间 ms、帧数、步长 s、步长 ms）：{ $timers }
run-watchdog-not-found = VIctory：在这个游戏版本中找不到对应的卡死检测逻辑，保留原有行为。
run-watchdog-disabled = VIctory：已关闭游戏的 30 秒卡死检测，长时间停顿不会因此触发 +0x23cf683 崩溃。（设置 VICTORY_TITLE_WATCHDOG=1 可保留检测。）
run-watchdog-disable-failed = VIctory：关闭游戏卡死检测失败：{ $error }
run-title-loaded-dll = 游戏已在地址 { $address } 加载 DLL { $name }
