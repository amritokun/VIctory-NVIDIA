# Launcher, downloads and startup diagnostics.
play-preload-explanation = 正在预加载着色器：先转换游戏的着色器，再编译先前运行使用的管线，并将加载时用到的管线写入缓存，减少游戏过程中的卡顿。
    预加载耗时取决于硬件性能，尤其是 CPU。关闭此窗口可中止，已完成的部分会保留，下次可继续。
    更新此版本或显卡驱动后，可能需要重新预加载。
play-clearing-shader-cache = 正在清除着色器缓存：{ $cache_dir } …
play-clear-cache-error = 清除 { $cache_dir } 中的着色器缓存失败。请确认游戏已退出。
play-cache-cleared = 着色器缓存已清除，释放约 { $mb } MB。着色器会在游戏中重新编译，也可通过预加载一次编译。
play-preload-complete = 着色器预加载完成，耗时 { $minutes } 分钟。正在启动游戏。
play-preload-stopped = 预加载运行 { $minutes } 分钟后停止（{ $s }），已完成的部分会保留。继续启动游戏。
play-preload-start-error = 预加载未能启动（{ $e }）。继续启动游戏。
play-no-localappdata = 未设置 %LOCALAPPDATA%，无法保存设置和日志
play-create-logs = 创建日志目录 { $logs }
play-create-download-dir = 创建目录 { $to }
play-write-download-script = 写入 { $script }
play-dlss-download-error = NVIDIA 文件下载失败（见上方信息），游戏将关闭 DLSS 和帧生成。
play-dlss-menu-download = F1 菜单已启用 DLSS，正在从 github.com/NVIDIA-RTX/Streamline 下载 NVIDIA 官方 DLSS 和帧生成文件（适用 NVIDIA 许可，约 70 MB，仅需下载一次）。
play-dlss-unavailable = 未找到 NVIDIA 文件，游戏将关闭 DLSS 和帧生成。可运行 `victory get-dlss` 下载。
play-dlss-missing = 本机尚未安装 NVIDIA 的 DLSS 和帧生成文件。可从 github.com/NVIDIA-RTX/Streamline 下载官方文件（适用 NVIDIA 许可，约 70 MB，仅需下载一次）。
play-dlss-skipped = 已跳过下载，游戏将使用内置的超分辨率。之后可运行 `victory get-dlss` 下载。
play-fsr-download-error = AMD 文件下载失败（见上方信息），游戏将关闭 FSR 3 帧生成。
play-fsr-unavailable = 未找到 AMD FSR 3 文件，此显卡将关闭帧生成。可运行 `victory get-fsr` 下载。
play-fsr-missing = 已选择 FSR 3 帧生成，本机尚未安装所需的 AMD 文件。
play-fsr-for-card = 显卡 { $card } 可使用 AMD FSR 3 帧生成（2 倍），本机尚未安装 AMD 文件。DLSS 帧生成需要 RTX 40 系列或更新的显卡。
play-fsr-download-source = 官方文件来自 github.com/GPUOpen-LibrariesAndSDKs/FidelityFX-SDK（适用 AMD 许可，约 30 MB，仅需下载一次）。
play-download-files-prompt = 现在下载吗？[Y/n]{ " " }
play-fsr-skipped = 已跳过下载，游戏将关闭帧生成。之后可运行 `victory get-fsr` 下载。
play-mfg-download-error = MFG Unlocker 下载失败（见上方信息），将继续启动游戏。
play-mfg-enable = 在游戏中按 F1 开启 MFG Unlocker，也可运行 `victory play --set VICTORY_MFG_UNLOCKER=1`。
play-mfg-explanation = 显卡 { $card } 支持 DLSS 超分辨率。NVIDIA 官方的 DLSS 帧生成需要 RTX 40 系列或更新的显卡。
    第三方模组 MFG Unlocker 可为 RTX 20 和 30 系列解锁 DLSS 帧生成（github.com/dashdogy/MFG-Unlocker，MIT 许可，约 5 MB）。NVIDIA 不提供支持，模组与此游戏的兼容性也未经验证。
    启用后会立即下载，以后在启用或准备好 DLSS 帧生成时自动加载。可在 F1 菜单关闭。关闭时此显卡使用 AMD FSR 3 帧生成（2 倍）。
play-mfg-prompt = 启用 MFG Unlocker 吗？[y/N]{ " " }
play-mfg-skipped = MFG Unlocker 保持关闭，之后可在 F1 菜单启用。
play-mfg-save-error = 无法保存选择（{ $e }），仅在此次启动中启用。
play-mfg-download = 正在下载已启用的 MFG Unlocker。
play-mfg-loaded = MFG Unlocker 已加载（{ $dll }），按退格键打开其菜单。
play-mfg-load-error = MFG Unlocker 加载失败（Windows 错误 { $code }），将继续启动游戏。
play-mfg-inactive = 已启用 MFG Unlocker。当前未使用 DLSS 帧生成（已关闭或选用了 AMD FSR 3），将在启用或准备好 DLSS 帧生成时加载。
play-mod-loaded = 模组 { $name } 已加载（{ $dll }）。
play-mod-load-error = 模组 { $name } 加载失败（Windows 错误 { $code }），将继续启动游戏。
play-create-runtime-dir = 创建 victory.exe 旁的目录 { $to }
play-starting-windows-powershell = 启动 Windows PowerShell
play-d3d12-download-error = Microsoft Direct3D 12 运行库下载失败（见上方信息）
play-card-qualifier = （{ $c }）
play-d3d12-windows-10-shader-model = 本机的 Direct3D 12 支持着色器模型 { $major }.{ $minor }{ $on }，游戏转换后的着色器需要 6.6。
    Windows 10 自带的 Direct3D 12 最高支持 6.5。Microsoft 提供的 D3D12 Agility SDK 支持 6.6。
play-d3d12-windows-10-root-signature = Windows 10 自带的 Direct3D 12 无法使用游戏转换后的着色器所需的根签名，游戏可能在启动时退出。Microsoft 提供的 D3D12 Agility SDK 支持这些根签名。
play-d3d12-device-unavailable = 本机的系统运行库未能创建 Direct3D 12 设备。游戏转换后的着色器需要着色器模型 6.6，Microsoft 提供的 D3D12 Agility SDK 支持该版本。
play-d3d12-download-source = 运行库来自 nuget.org（适用 Microsoft 许可，约 22 MB，仅需下载一次），将安装至 { $to }。
play-d3d12-download-prompt = 现在下载吗？[Y/n]{ " " }
play-d3d12-ready = Microsoft 运行库支持着色器模型 { $major }.{ $minor }。正在启动游戏。
play-d3d12-gpu-model = 使用 Microsoft 运行库后，显卡{ $on }仍仅支持着色器模型 { $major }.{ $minor }。
play-d3d12-device-error = 使用 Microsoft 运行库后仍无法创建 Direct3D 12 设备。
play-d3d12-fallback = 将使用 Windows 10 自带的 Direct3D 12，游戏可能在启动时退出。之后可运行 `victory get-d3d12` 下载较新的 Microsoft 运行库。
play-d3d12-model-too-old = 本机的 Direct3D 12 支持着色器模型 { $major }.{ $minor }{ $on }，游戏需要 6.6。所有着色器都会加载失败，游戏将立即退出。{ $advice }
play-d3d12-install-advice = 请运行 `victory get-d3d12` 将新运行库下载到 victory.exe 旁的 D3D12 目录，或使用 Windows 11。
play-d3d12-update-windows-10 = Microsoft 的新运行库已安装在 victory.exe 旁的 D3D12 目录中，但当前 Windows 10（内部版本 { $build }）未能加载。Windows 10 需要 1909 版及对应更新（18363.1350，或适用于 2004 和 20H2 的 19041.789）。1809 和 LTSC 2019 不支持。请通过 Windows 更新升级系统，或更新显卡驱动。
play-d3d12-update-driver = Microsoft 的新运行库已安装在 victory.exe 旁的 D3D12 目录中。请更新显卡驱动，或使用 Windows 11。
play-no-page-file = 未设置分页文件
play-page-file-at-most-gb = 分页文件最大 { $mb } GB
play-memory-warning = Windows 最多可为程序分配 { $total_gb } GB 内存（物理内存 { $ram_gb } GB，{ $file }）。
    游戏运行时可能占用约 48 GB。内存用尽后游戏将停止，并可能显示“Failed to allocate”。
    在开始菜单搜索“查看高级系统设置”，依次打开“性能”下的“设置”、“高级”、“虚拟内存”下的“更改”。
    勾选“自动管理所有驱动器的分页文件大小”，或将最大值设为至少 { $needed_mb } MB，然后重启 Windows。
play-current-exe = 无法获取当前程序路径
play-game-not-found = 在程序所在目录（{ $here }）中找不到 { $GAME }。请将程序放入自己的游戏文件目录，或运行 `victory play <{ $GAME } 的路径>`。
play-file-not-found = 找不到文件 { $exe }
play-create-home = 创建目录 { $home }
play-mouse-keyboard-enabled = 已启用键鼠，按键和灵敏度设置位于 { $file }
play-first-start-preload = 首次启动此版本的 victory.exe：将在进入游戏前预编译所有着色器。此步骤只执行一次，需要一些时间，可避免首次运行时帧率降至约 14 FPS。
play-dll-proxies = 在程序所在目录检测到代理 DLL：{ $modules }（如 MFG Unlocker）。Windows 会加载这些文件。
play-fsr-without-dlss = 帧生成已关闭：FSR 3 帧生成需要启用 DLSS 超分辨率。
play-series-s-without-dlss = Series S 画面已恢复为 1280×720，其他分辨率需要 DLSS。
play-write-log = 写入日志 { $log }
play-log = 日志：{ $log }
play-keep-ram = 内存：至少保留 { $gb } GB 游戏数据在物理内存中（VICTORY_KEEP_RAM_GB）。
play-keep-ram-error = 内存：Windows 无法保留 { $gb } GB 物理内存（错误 { $error }），将继续启动游戏。
play-press-enter-close-window = 按回车键关闭此窗口。

warm-read-file = 读取 { $path }
warm-create-dir = 创建目录 { $path }
warm-shared-used-only = VICTORY_WARM_SHARED 仅用于 `warm --used`，本次继续使用驱动的缓存。
warm-shared-library-missing = VICTORY_WARM_SHARED：{ $path } 中未找到 { $file }，已有的完成标记将被忽略。
warm-plan = 已知管线 { $known } 条，已编译 { $cached } 条（{ $fingerprint }，显卡：{ $card }），失败 { $bad } 条。使用 { $jobs } 个进程编译剩余 { $pending } 条。
warm-progress = 管线预编译 { $done }/{ $total }，已用时 { $seconds } 秒
warm-pipeline-error = 管线 { $index } { $key }：{ $error }
warm-summary = 编译 { $done } 条管线，耗时 { $seconds } 秒（{ $refused } 条未创建主机管线，{ $crashed } 条导致进程退出）。每条耗时（毫秒）：中位数 { $median }，P90 { $p90 }，P99 { $p99 }，最长 { $max }，累计 { $sum } 秒。
warm-shared-library-plan = 主机管线库：使用 { $threads } 个线程编译 { $total } 条管线
warm-shared-library-summary = 主机管线库：已存储并标记 { $done }/{ $total } 条管线，耗时 { $seconds } 秒
warm-library-plan = 使用 { $threads } 个线程将 { $total } 条管线写入管线库（加载时使用的管线和编译缓慢的管线）
warm-library-progress = 管线库写入进度 { $done }/{ $total }，已用时 { $seconds } 秒
warm-library-summary = 已将 { $done }/{ $total } 条管线写入管线库，耗时 { $seconds } 秒

translate-precompile-progress = 已缓存 { $shaders } 个着色器，正在处理文件 { $file }/{ $files }（文件进度 { $file_percent }%，数据进度 { $byte_percent }%），已用时 { $seconds } 秒
translate-precompile-summary = 已缓存 { $done } 个着色器，{ $failed } 个转换失败，耗时 { $seconds } 秒
translate-precompile-error = { $count }  { $reason }  （示例：{ $hash }）

steam-directory-error = 无法确定当前程序所在的目录。
steam-script-missing = 在程序所在目录（{ $path }）中找不到 { $script }。
steam-starting = 正在通过 { $shell } 启动 { $script }
steam-arguments = 参数：{ $arguments }
steam-powershell-error = 无法启动 Windows PowerShell：{ $error }
steam-arguments-required = 未提供参数，请指定游戏可执行文件。
steam-launch-options = 在 Steam 中右键单击游戏，进入「属性」中的「启动选项」，然后输入下方一行：
steam-argument-file = 也可以将这行写入程序旁的 { $path }。
steam-script-options = 也可以使用脚本参数，例如 -FrameGen、-SeriesS、-Dlss balanced 或 -Fps 60。
steam-script-documentation = 完整选项说明见 { $path } 开头。

translate-no-hashes = { $path } 中没有 16 位着色器哈希
translate-containers = 容器：{ $count } 个（已跳过 { $duplicates } 个重复项）
translate-programs = 程序：已转换 { $translated }/{ $count } 个，共 { $instructions } 条 IR 指令
translate-structured = 结构化：{ $done }/{ $total } 个，向量指令 { $vector } 条，带保护条件 { $guarded } 条，使用不透明掩码 { $opaque } 条；逐通道分支 { $lanes } 条，一致分支 { $uniform } 条
translate-resources = 资源追踪：{ $done }/{ $total } 个，已加载描述符 { $loaded } 个，构建 { $built } 个，常量 { $constant } 个；标量访问 { $scalar } 次，动态计算 { $dynamic } 次
translate-used-resources = 资源使用条目 { $used } 个：{ $untraced } 个未追踪（{ $untraced_resources }），{ $unlisted } 个已追踪参数未列出
translate-io = I/O 提升：{ $done }/{ $total } 个顶点和像素程序完成（{ $interpolated } 次插值，{ $vertex } 个顶点值；导出 { $exports }，保留 { $f16 } 对 f16）
translate-dxil-graphics = DXIL 顶点和像素程序：生成 { $emitted }/{ $total } 个，验证 { $validated } 个，创建 { $pipelines } 条管线
translate-dxil-compute = DXIL 计算程序：生成 { $emitted }/{ $total } 个，验证 { $validated } 个，创建 { $pipelines } 条管线
translate-dxil-mesh = DXIL 网格程序：生成 { $emitted }/{ $total } 个，验证 { $validated } 个，创建 { $pipelines } 条管线
translate-pair = 管线组合 { $vertex } + { $pixel }：{ $result }
translate-pipeline-created = 已创建管线
translate-not-emitted = 未生成
translate-warm-progress = 预热：已处理 { $done } 个着色器，耗时 { $seconds } 秒
translate-warm-all = 全部
translate-warm-time-limit = （已达到时间上限）
translate-warm-summary = 预热：请求 { $asked } 个哈希，找到 { $found } 个，新转换 { $translated } 个，已缓存 { $cached } 个，失败 { $failed } 个；使用 { $threads } 个线程，耗时 { $seconds } 秒{ $stopped }
translate-validator = DXIL 验证器　{ $path }
