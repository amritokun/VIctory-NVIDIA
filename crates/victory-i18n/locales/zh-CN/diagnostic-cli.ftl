### Replay and shader info command help

cli-replay-arg-folder = VICTORY_RECORD 指定的文件夹（使用最近一次捕获），或某次捕获的文件夹。
cli-replay-arg-loops = 重复回放该帧的次数。
cli-replay-arg-no-restore = 连续回放时保留上一轮对资源的改动。
cli-replay-arg-timing = 计时范围：lists 按命令列表计时，detailed 按命令计时并会产生额外开销。
cli-replay-arg-top = 详细计时列出的管线数。
cli-replay-arg-image = 输出图片路径，默认在捕获目录中写入 replay.png。
cli-replay-arg-compare = 先按原始设置回放，再按当前设置回放，并输出两份结果。
cli-replay-arg-no-barriers = 跳过无序访问屏障。
cli-replay-arg-merge-barriers = 合并中间没有 GPU 工作的屏障调用。
cli-replay-arg-skip-clamps = 使用首轮回放的参数限幅结果。
cli-replay-arg-batch-clamps = 像 VICTORY_INDIRECT_BATCH 一样批量限制间接参数。值为 2 时，每次间接分派前都等待。
cli-replay-arg-skip-hash-passes = 跳过显卡缓冲区的哈希和比较过程。
cli-replay-arg-buffers = 选择缓冲区的位置：as-recorded 保持捕获时的位置，vram 使用显存，sysmem 使用系统内存。
cli-replay-arg-only-buffers = 配合 --buffers，只处理符合所有筛选条件的缓冲区。支持 name=<text>、min=<bytes>、max=<bytes>、seen=<No, Cached, Combined>、id=<a>..<b>，或用 ! 反选。可重复指定。
cli-replay-arg-one-submit = 整个帧只调用一次 ExecuteCommandLists。
cli-replay-arg-no-merge = 根据捕获的命令，让 CPU 写入的副本覆盖显卡写入的数据。
cli-replay-arg-wait-all = 每次绘制、分派、复制和清除后都等待完成。
cli-replay-arg-wait-lists = 分别提交每个命令列表并等待其完成。
cli-replay-arg-pace = 每次提交后等待的毫秒数，模拟游戏准备下一次提交时的 GPU 空闲时间。
cli-replay-arg-awake = 回放期间保持显卡频率（VICTORY_CARD_AWAKE=1）。
cli-replay-arg-breadcrumbs = 在每条命令后记录系统 DRED 追踪标记（VICTORY_D3D12_DRED=light）。
cli-replay-arg-only = 只执行指定序号的命令列表，例如 3..7 或 5。其它列表仍执行屏障。
cli-replay-arg-skip-shader = 跳过管线名称或 DXIL 哈希包含指定文本的工作。可重复指定。
cli-replay-arg-diverge = 从相同内存状态重复运行每个列表指定次数，找出造成回放结果不同的命令。
cli-replay-arg-diverge-picture = 从每个列表开始，用相同内存状态重复运行剩余帧指定次数，定位画面出现差异的位置。
cli-replay-arg-draws = 在 --lists 指定的一个列表中，单独重复运行管线名称匹配的每次绘制，次数由 --diverge 指定，并报告结果种类。
cli-replay-arg-watch = 跟踪哪些列表改写了缓冲区数据。配合 --lists 细化到命令。格式为 <resource>:<offset>:<bytes>，资源 ID 使用十进制，偏移和字节数使用十六进制。可重复指定。
cli-replay-arg-commands = 对一个列表使用 --diverge-picture 时，限制检查的命令范围，例如 0..900。
cli-replay-arg-step = 配合指定单个列表的 --diverge-picture，按指定的命令数步进。
cli-replay-arg-lists = 配合 --diverge、--diverge-picture 或 --pixel，只检查指定列表范围，例如 3..7。
cli-replay-arg-roots = 配合 --diverge，限制在单个列表中报告的命令数。
cli-replay-arg-check-written = 列出回放修改后没有还原的资源。
cli-replay-arg-upcopies = 回放两次并报告 CPU 副本与显卡缓冲区内容不一致的位置，以及着色器写入但未声明的区域。
cli-replay-arg-slots = 显示命令常量引用的堆槽内容。格式为 <list>:<command>。
cli-replay-arg-dump = 将名称包含指定文本的管线 DXIL 写入捕获目录下的 shaders 文件夹。
cli-replay-arg-listing = 仅输出帧的缓冲区和指定命令列表的命令，例如 3..7。
cli-replay-arg-flow = 仅输出指定列表的分派绑定，例如 3..7。
cli-replay-arg-flow-draws = 配合 --flow，同时输出绘制绑定。
cli-replay-arg-flow-slots = 配合 --flow，限制每处显示的堆槽数。
cli-replay-arg-images = 回放一帧并将纹理值保存为图片。参见 --texture 和 --until。
cli-replay-arg-texture = 配合 --images，指定 <resource>[.<subresource>]。可重复指定，默认包括着色器写入的所有纹理。
cli-replay-arg-least = 配合 --images 且未指定 --texture 时，选择达到此纹素数的纹理。
cli-replay-arg-width = 配合 --images，限制输出图片的最大宽度。
cli-replay-arg-raw = 配合 --images，同时输出原始纹理值。
cli-replay-arg-until = 运行到 <list>:<command> 指定的命令，之后只执行屏障。
cli-replay-arg-pixel = 定位改变指定像素的命令。画面坐标用 <x>,<y>，纹理坐标用 <resource>[.<subresource>]:<x>,<y>。可重复指定，并可用 --lists 缩小范围。
cli-replay-arg-of = 配合 --pixel，指定输入坐标对应的画面尺寸，例如 1280x720。
cli-replay-arg-depth = 配合 --pixel，同时检查深度目标。
cli-replay-arg-targets-only = 配合 --pixel，跳过着色器可能通过无序访问写入的纹理。
cli-replay-arg-split = 配合 --pixel，逐次运行指定间接调用的绘制。格式为 <list>:<command>，可重复指定。
cli-replay-arg-shaders = 如果指定目录内有与原始着色器哈希匹配的 <hash>.dxil，就使用该文件。
cli-replay-arg-shaders-b = 配合 --compare，第二次回放使用的着色器目录。
cli-replay-arg-retranslate = 只重新转换本次捕获的着色器，供 --shaders 使用。先从游戏文件收集容器并存入捕获目录旁的 containers。
cli-replay-arg-view-limit = 配合 --retranslate，指定捕获时视图堆的空槽索引，0 表示不设限制。
cli-replay-arg-raw-views = 配合 --retranslate，指定捕获时原始视图副本的起始槽，0 表示不使用。
cli-replay-arg-debug-layer = 启用 D3D12 调试层，会降低回放速度。
cli-shader-info-arg-paths = 要扫描着色器容器的文件或文件夹。

### Replay CLI errors and progress

replay-invalid-range = { $argument } 的值 { $value } 无效，请输入列表序号或范围（例如 3..7）
replay-invalid-command = { $argument } 的值 { $value } 无效，请使用 <list>:<command> 格式
replay-invalid-texture = --texture 的值 { $value } 无效，请使用 <resource>[.<subresource>] 格式
replay-invalid-of = --of 的值 { $value } 无效，请输入 <width>x<height>（例如 1280x720）
replay-invalid-pixel = --pixel 的值 { $value } 无效，请输入 <x>,<y> 或 <resource>[.<subresource>]:<x>,<y>
replay-invalid-watch = --watch 的值 { $value } 无效，请使用 <resource>:<offset>:<bytes> 格式
replay-lookup-containers = 正在从游戏文件查找 { $missing } 个容器，总共需要 { $total } 个
replay-missing-containers = 有 { $count } 个容器未找到
replay-translation-summary = 已转换 { $done } / { $total } 个着色器，耗时 { $seconds } 秒

### Shader info output

shader-info-skipping-large = 已跳过大文件 { $path }
shader-info-corrupt-record = 记录损坏：{ $record }
shader-info-stage-io = { $stage } 阶段 I/O：{ $io }
shader-info-native = 原生代码 { $stages }
shader-info-native-error = 原生代码：{ $error }
shader-info-program = { $kind } { $model } 位码 { $bytes } B，xdat { $xdat }，xbop { $xbop }
shader-info-no-dxil = 没有可解析的 DXIL 程序
shader-info-summary = 找到的容器             { $count }（分布在 { $files } 个文件中）
shader-info-with-dxil = 包含 DXIL 段           { $count }
shader-info-with-bitcode = 包含 LLVM 位码         { $count }
shader-info-standard-layout = PC 标准布局            { $count }
shader-info-xdat-prefix = 带 XDAT 前缀           { $count }
shader-info-xbop-trailer = 带 xbop 后缀           { $count }
shader-info-with-native = 包含原生代码           { $count }
shader-info-native-unreadable = 原生代码无法读取       { $count }：{ $error }
shader-info-decoded = 已解码的程序           { $count }（共 { $instructions } 条指令）
shader-info-decode-failed = 解码失败               { $count }：{ $error }
shader-info-unknown-opcode = 操作码表未收录         { $opcode } x{ $count }
shader-info-none-found = （未找到着色器。着色器可能位于压缩或加密的归档中。）
