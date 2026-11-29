log-gpu-ahead-lowspec-ahead-pool-pressure-bytes = 低配模式的预分配池占用（字节）
log-gpu-ahead-no-thread-for-the-buffers-made-ahead = 无法启动缓冲区预分配线程，将按需分配
log-gpu-ahead-textures-uploaded-ahead-of-the-lists-victory = 在清单之前上传的纹理(VICTORY_UPLOAD_AHEAD=1),自开始以来: { $n },{ $value1 },MB,{ $value2 }ms从要求到要求到要求,是最长的{ $value3 };{ $value4 }拒绝,{ $value5 }等待列表
log-gpu-ahead-uploads-ahead-did-not-run = 前方上传未运行
log-gpu-alias-rt-alias-rt-failed-to-create-tier-2 = 渲染目标别名：创建 Tier-2 堆块失败
log-gpu-alias-rt-alias-rt-heap-chunk-failed-residency = 渲染目标别名：堆块驻留失败
log-gpu-alias-rt-alias-rt-tile-count-exceeds-xbox-pages = 渲染目标别名：分块数超过 Xbox 页数 32 块以上，改用已提交资源
log-gpu-alias-rt-alias-rt-updatetilemappings-failed-falling-back-to = 渲染目标别名：UpdateTileMappings 失败，改用已提交资源
log-gpu-alias-rt-physical-page-transient-rt-aliasing-active = 已启用基于物理页的临时渲染目标别名
log-gpu-alias-rt-physical-page-transient-rt-aliasing-victory-alias = 基于物理页的临时渲染目标别名（VICTORY_ALIAS_TARGETS=0 可关闭）
log-gpu-ambient-a-stand-in-for-reflections-without-the = 用于没有场景深度的反射(VICTORY_AMBIENT_SPECULAR_BOUND=1)
log-gpu-ambient-a-stand-in-for-the-indirect-light = 间接光线的立体
log-gpu-ambient-neutral-probe-replacement-recorded-victory-probe-neutral = 中性探测器替换记录(VICTORY_PROBE_NEUTRAL )
log-gpu-ambient-neutral-probe-replacement-unavailable = 无法替换中性探测器
log-gpu-ambient-no-stand-in-for-reflections-without-the = 没有场景深度的反射,没有站立状态
log-gpu-ambient-no-stand-in-for-the-indirect-light = 间接光线没有站立位置
log-gpu-ambient-no-thread-to-make-the-stand-in = 无线线可以让间接光线站立
log-gpu-ambient-the-passes-of-the-stand-in-for = 间接灯光的立面通过
log-gpu-ambient-the-stand-in-keeps-the-traced-indirect = 将追踪到的间接光线保留在一个波段(VICTORY_AMBIENT_RT )
log-gpu-ambient-victory-ambient-rt-is-not-least-most = VICTORY_AMBIENT_RT 需使用 <下限>,<上限> 格式，未启用范围配置
log-gpu-ambient-victory-ambient-rt-needs-victory-ambient-share = VICTORY_AMBIENT_RT 需要 VICTORY_AMBIENT=<占比> 指定估算值，未启用范围配置
log-gpu-ambient-victory-ambient-rt-only-least-most-are = VICTORY_AMBIENT_RT 仅接受 <下限>,<上限>
log-gpu-awake-the-card-is-kept-awake-by-turns = 纸牌是靠转弯保持清醒的
log-gpu-awake-the-card-is-not-kept-awake = 那张卡片没有保持清醒
log-gpu-behind-a-present-went-past-work-whose-parts = 当前已过的工作, 其部件尚不清楚: 框架显示时没有图纸
log-gpu-behind-a-queue-still-stood-at-a-wait = 队列仍然处于等待状态 :未满足
log-gpu-behind-no-thread-to-prepare-submissions-the-threads = 没有线程来准备提交文件: 让他们这样做的线程
log-gpu-behind-slow-submission-worker-job = 缓慢的工人工作
log-gpu-behind-submissions-are-prepared-and-sent-by-a = 由独立线程准备并发送异步提交（VICTORY_ASYNC_SUBMIT=1）
log-gpu-behind-submissions-prepared-by-a-thread-of-ours = 独立线程异步准备提交（VICTORY_ASYNC_SUBMIT）：每帧准备 { $value1 } 次，分布于 { $value2 } 次呈现，入队时平均深度 { $value3 }、最大 { $value4 }。线程工作 { $value5 } ms，持锁取出已转换列表另耗时 { $value6 } ms。游戏线程等待队列空间 { $value7 } ms，等待呈现 { $value8 } ms，清空队列 { $value9 } ms（{ $value10 } 次）。需要等待且未在呈现时完成 { $value11 } 次，{ $value12 } 次与前次提交合并准备（VICTORY_JOIN_PARTS）
log-gpu-behind-victory-async-submit-1-needs-the-relay = VICTORY_ASYNC_SUBMIT = 1 需要中继和在等待时剪切列表: 提交书由制作它们的线程编写
log-gpu-book-slot-check-a-round-of-the-view = 插槽检查:在{ $value1 } s:{ $value2 } 插槽,{ $value3 } 无效,{ $value4 } 纹理,{ $value5 } 缓冲; { $value6 } 名已去,{ $value7 } 书中从未有的; 书中存在{ $live } 物已去,{ $gone } 物已去; 纹理没有地址 { $unknown }
log-gpu-book-slot-check-view-slot-slot-names-part = 档次检查:查看档{ $slot } 名称{ $part } { $base }({ $value1 }),{ $text };自{ $value2 } s;{ $value3 }以来看到.
log-gpu-camera-fsr-4-decoded-first-velocity-pass-camera = FSR 4: 解码第一个速度-通过相机
log-gpu-capture-24-bit-depth-plane-values-value-texels = 24 位深度平面值( 值, texels)
log-gpu-capture-capture-request-could-not-be-consumed = 无法使用捕获请求
log-gpu-capture-capturing-the-requested-frame = 抓取请求的框架
log-gpu-capture-f9-this-frame-and-its-targets-are = F9:这一框架及其目标被俘获
log-gpu-capture-frame-not-saved = 未保存的框架
log-gpu-capture-frame-not-saved-not-8-bit-color = 未保存的框架 :不是 8 位颜色
log-gpu-capture-frame-saved = 框已保存
log-gpu-capture-stencil-plane-values-value-texels = 恒温平面值( 值、 特克塞尔)
log-gpu-capture-target-not-dumped-format = 未倾弃的目标:格式
log-gpu-capture-target-texel = 目标 Texel
log-gpu-capture-target-values = 目标值
log-gpu-capture-target-values-as-packed-light = 目标值为包装光线
log-gpu-capture-target-values-as-words = 目标值为单词
log-gpu-capture-the-first-frame-of-500-draws-or = 第一帧500幅或以上的图: 框 { $value1 }和{ $value2 } 被捕获
log-gpu-card-steps-a-fill-put-off-to-the-card = 卡片转弯时的填充延迟失败:该卡会运行它的提交文件
log-gpu-card-steps-card-steps-copies-done-on-the-card = 在卡片步骤上,在卡片落地前所读的复制件,每帧(VICTORY_CARD_FORWARD = { $value1 }):{ $value2 }提交件拒绝刷新另一个主机副本,{ $value3 }在CPU上读;{ $value4 }在卡片上带入另一个主机副本,{ $value5 } KB.
log-gpu-card-steps-card-steps-the-title-wrote-a-constant = 卡片步骤:游戏在读取其发送的提交文件后写下一个常数缓冲;从现在开始填充到那里等待
log-gpu-card-steps-done-on-the-card-per-frame-n = 在卡片上完成,每帧:{ $n }从{ $value1 } + { $value2 }的主机副本中填充{ $len }字节(最后的{ $src }).
log-gpu-card-steps-done-on-the-card-per-frame-n-2 = 在卡片上完成的每帧:{ $n } { $len }字节的复制件,从{ $value1 } + { $value2 }(最后{ $src })的复制件到{ $value3 } + { $value4 }(最后{ $dst })的复制件.
log-gpu-card-steps-fills-behind-a-copy-at-its-place = 复制件后面的后面是卡片上的复制字节,每个框(VICTORY_PLACED_FILLS=1):{ $served }
log-gpu-card-steps-fills-on-learned-pages-are-done-when = 当卡片送达时填入学习页(VICTORY_LATE_FILLS=1)
log-gpu-card-steps-no-thread-for-fills-put-off-to = 没有线程可以让填充到卡片的转角: 准备时完成
log-gpu-card-steps-steps-done-on-the-card-instead-of = 在卡片上而不是在等待飞行时所完成的步骤,每帧(VICTORY_CARD_STEPS = { $value1 }):{ $value2 }填充,{ $value3 }缓冲复制,{ $value4 } KB在{ $value5 }拷贝中填入缓冲器(VICTORY_CARD_STEPS_JOIN = { $value6 });{ $value7 }提交材料被拒绝并等待;{ $value8 }填充,其位置的复制件取自其字节(VICTORY_PLACED_READS).
log-gpu-card-steps-submissions-refused-for-the-card-s-steps = 拒绝填写卡片步骤,每帧:{ $value1 }
log-gpu-cardmeter-card-6-2-ms-a-frame-in = { $value1 }s在 { $value2 } 列表中的框: { $name }
log-gpu-cardmeter-card-time-by-pipeline-from-where-it = 按输油管计算卡片时间(从捆绑处到下一个处),每帧超过{ $value1 }帧:{ $value2 }ms 装在{ $value3 }捆绑的{ $value4 }输油管中;最大如下:
log-gpu-cardmeter-card-time-of-the-title-s-lists = 按绑定内容统计游戏列表在 GPU 上的耗时（过去 { $value1 } 帧）：每帧 { $value2 } ms，涉及 { $value3 } 个列表和 { $value4 } 种类别，主要类别如下
log-gpu-cardmeter-pipeline-6-2-ms-a-frame-in = { $value1 }s 装订的 { $value2 } 框架 ({ $value3 }我们各): { $name }
log-gpu-cardmeter-the-card-s-time-is-measured-by = 该卡的时间按列表的种类来测量,每个列表开始和结束的时间戳(VICTORY_CARD_METER=0:不)
log-gpu-cardmeter-the-card-s-time-per-frame-by = 每帧 GPU 耗时（按命令列表类型统计，延迟一秒读取）：游戏命令列表和呈现复制耗时 { $value1 } ms（{ $value2 } 个列表），刷新显存副本耗时 { $value3 } ms（{ $value4 } 个列表），比较副本耗时 { $value5 } ms（{ $value6 } 个列表）
log-gpu-combined-combined-sr-readback-beginning-outside-measured-presents = 合并 SR 复读起始( 外部计量的显示)
log-gpu-combined-combined-sr-readback-complete-including-cpu-reference = SR 复读完成(包括第CPU号参考检查)
log-gpu-compilemem-compile-memory-a-driver-compile-starts-only = 编译内存：扣除正在编译的预计用量后，系统剩余可提交内存高于下限时，才启动新的驱动编译（单次初估 { $value1 } MB，随后根据实测调整）。可用物理内存低于软下限时改为串行编译（VICTORY_COMPILE_MEMORY=0 可关闭）
log-gpu-compilemem-compile-memory-process-mb-private-mb-in = 编译内存：进程私有内存 { $value1 } MB，工作集 { $value2 } MB，系统可用内存 { $value3 } MB，剩余可提交内存 { $value4 } MB。缓冲区镜像 { $value5 } MB，纹理暂存 { $value6 } MB。正在编译 { $running } 项（峰值并发 { $concurrent }），已启动 { $started } 项，已完成 { $finished } 项，{ $waiting } 项曾等待启动（累计 { $waitMs } ms），{ $deferred } 项延后。单次预计 { $estimate } MB（初估 { $initial } MB，采样 { $samples } 项，平均 { $average } MB，近期最大 { $peak } MB）。占用最高的编译：{ $measured ->
        [none] 暂无
       *[present] { $largest }
    }
log-gpu-compilemem-no-compile-memory-sampler = 没有编译内存样本
log-gpu-copystat-barriers-in-groups-1-a-frame-of = 各类障碍: { $value1 } 类框架 { $kind } (0全球, 1纹理, 2 缓冲), 同步 { $sync_before } -> { $sync_after }, 访问 { $before } -> { $after }
log-gpu-copystat-copied-from-src-x-len-x-memory = 从{ $src } + { $len } (纪念{ $kind }):{ $value1 } x/frame,{ $value2 } MB/frame,{ $value3 }ms/frame)复制.
log-gpu-copystat-copied-whole-from-src-x-len-x = 从{ $src } + { $len } : { $value1 } x/frame, { $value2 } MB /frame, { $value3 }ms/frame 复制全文从{ $src } + { $len } : { $value1 } x/frame, { $value2 } MB /frame, { $value3 }ms/frame, { $value3 }ms/frame.
log-gpu-copystat-copied-whole-memory-not-watched-1-ms = 复制整件( 内容未查看) : { $value1 }在 { $value2 } 范围内每帧 20ARG0XX ms; 最大
log-gpu-copystat-guards-over-several-views-of-a-page = 守护网页上的多个视图,自开始以来: { $together } 块与他们的其它视图一起守护, { $written } 视图通过另一段写入打开, { $mapped } 范围打开, 因为它们的视图被映射出来
log-gpu-copystat-host-memory-reclamation-since-the-start-copies = 自启动以来,主机内存回收: { $copies }未放大的纹理副本在主机压力下放行({ $value1 } MB); { $blocks }空池块放行到Windows({ $value2 } MB)
log-gpu-copystat-list-calls-by-method-all-threads-victory = 按方法排列的列表调用,所有线程 (VICTORY_CALL_STATS = 1): { $value1 }
log-gpu-copystat-list-calls-by-thread-threads = 按线索排列的列表调用: { $value1 } 线程; { $value2 }
log-gpu-copystat-memory-in-blocks-victory-texture-pool-0 = 区块内存(VICTORY_TEXTURE_POOL = 0 关闭): { $textures } MB 纹理,{ $staging } MB 其中转缓冲器
log-gpu-copystat-memory-kept-beside-the-lines-below-shader = 内存保存在以下行边: { $value1 } 阴影容器 { $value2 } MB, { $value3 } 翻译 { $value4 } MB; 管线库文件 { $value5 } MB(它的最后保存写作 { $value6 } MB)
log-gpu-copystat-memory-let-go-since-the-start-windows = 自启动以来,内存被松开:{ $value1 }窗口在缓冲器外 { $value2 } MB,{ $value3 } 中转缓冲器 { $value4 } MB;在存续的窗口中,{ $value5 } MB位于每个窗口要求的最低地址和最高地址之间.
log-gpu-copystat-memory-map-other-private-allocations-by-size = 内存图,按大小划分的其他私人分配,{ $value1 }最大组群 { $total }(承诺,内存):{ $value2 }
log-gpu-copystat-memory-map-regions-ms = 记忆图({ $value1 }区域,{ $value2 }ms):{ $value3 }
log-gpu-copystat-memory-map-the-title-s-heaps-by = 内存图,游戏由制作者排列: 书写观察(游戏分配,我们的竞技场) { $ours } 分配,{ $value1 } MB;其他 { $value2 } 分配,{ $value3 } MB按大小和保护,{ $shown } 最大组群 { $kinds }:{ $by_size }; 最大组群 { $value4 }
log-gpu-copystat-memory-map-the-title-s-heaps-not = 内存图,自上一张地图以来,游戏的堆没有被记录下来:{ $value1 }分配款到来,{ $value2 } MB ({ $came_by_size });{ $grew }增长 { $value3 } MB;{ $went }前进,{ $value4 } MB
log-gpu-copystat-memory-of-streamed-out-textures-host-copies = 流出纹理的内存:游戏所填充的纹理主机复制件,其内存现在没有映射{ $value1 } MB,其中{ $value2 } MB仍用一个插槽显示(估计每16次);自开始扫荡后,先放{ $value3 }此类复制件({ $value4 } MB;VICTORY_SWEEP_UNMAPPED = 0:不);流出{ $value5 }时放弃的插槽显示中性的纹理,其中{ $value6 }在记忆返回时排行第一(VICTORY_GONE_NEUTRAL = 0:无效,如前)
log-gpu-copystat-memory-of-textures-title-textures-have-no = 纹理的内存:{ $value1 } 游戏纹理尚未有主机副本(游戏内存的{ $value2 } MB);主机副本:{ $value3 } 活着 { $value4 } MB;主机副本:{ $value5 } 活着 { $value6 } MB(其中安放的{ $value7 }),{ $value8 } 放手,{ $value9 } MB 和{ $value10 }自开始,{ $value11 } XX MB 和 { $value10 }再次制作;{ $value12 }主机副本全部制作;由于缺少房间而无任何通行证:{ $value13 };卡:{ $value14 } MB 使用与它共享的{ $value15 } MB,{ $value16 } MB
log-gpu-copystat-memory-placed-textures-of-them-were-asked = 内存, 放置纹理 :其中{ $value1 }在描述中再次被请求加上其他填充词(自填充符离开密钥后, 每一个资源和主机副本; VICTORY_PLACED_FILLER = 1 保存它)
log-gpu-copystat-root-srv-tables-per-frame-0-bytes = 根 SRV 表格,按框架: 要求的 { $value1 } 字节主机副本,其中 { $value2 } 被忽略为覆盖较早的尾端( VICTORY_ROOT_TAILS )
log-gpu-copystat-sweeps-with-a-limit-since-the-start = 自开始以来(卡在线上)有限制的扫射:{ $value1 }, 要求放开{ $value2 } MB, 放开{ $value3 } MB, { $value4 } 足够旧的拷贝
log-gpu-copystat-table-entries-not-made-afresh-per-frame = 表格条目未重新制作,按框架分列:{ $value1 },{ $value2 },原样保留(VICTORY_TABLE_SAME)
log-gpu-copystat-tables-with-no-room-that-read-the = 表格,没有读取相同记录的空档,按框排列:{ $value1 },{ $value2 }
log-gpu-copystat-texture-blocks-by-how-full-they-are = 纹理区块按其饱满程度排列(VICTORY_POOL_FULLEST=0:第一个区块带房间的片段):低于25% { $q0 },25-50% { $q1 },50-75% { $q2 },75% 和更多 { $q3 }
log-gpu-copystat-texture-memory-kept-soft-budget-victory-texture = 纹理内存保存:软预算{ $value1 }(VICTORY_TEXTURE_SOFT_MB),扫过它{ $value2 };空纹理块现保存在最多{ $value3 }(VICTORY_SPARE_BLOCKS).
log-gpu-copystat-the-card-s-time-by-command-timing = 按命令( 模式运行) 的卡片时间,所有 { $value1 } 类型 共 : { $value2 }ms a frame;按第一个字 : { $value3 }
log-gpu-copystat-the-card-s-time-by-command-timing-2 = 按命令计算卡片的时间(图) : { $value1 } ms a frame in { $value2 } commands a frame, 最长的{ $value3 } ms: { $what }
log-gpu-copystat-the-card-s-time-by-what-ran = 该卡的时间按运行时间计算:{ $value1 }s在{ $value2 }提交书中是一个帧:{ $value3 }
log-gpu-copystat-the-title-s-barrier-group-calls-per = 游戏的屏障组呼叫,每个帧:{ $value1 }结束无序访问,{ $value2 }只开始一个,{ $value3 }名称无
log-gpu-copystat-the-title-s-writes-beside-the-guards = 自开始以来,游戏写在警卫旁边:{ $copies }拷贝(VICTORY_COPY_BESIDE = 1),{ $blocks }块,{ $opened }打开;{ $stores }商店(VICTORY_STORE_BESIDE = 1),{ $unknown }不理解,{ $full }块为太多的打开; 留待改变:{ $stayed }商店,{ $copied_same }部分拷贝,{ $records }份描述;最繁忙的商店(离开/更改):{ $value1 }
log-gpu-copystat-thread-id-submitted-1-x-frame-between = 线条{ $id }提交了{ $value1 }x/框架:在提交文件之间,{ $value2 }ms(运行{ $value3 }ms用户+{ $value4 }ms内核;列表中运行{ $value5 }ms用户+{ $value7 }ms内核,{ $value8 }ms等待提交文件锁),其中运行{ $value6 }ms用户+{ $value7 }ms内核,{ $value8 }ms等待提交文件锁.
log-gpu-copystat-waiting-for-the-card-per-frame-1 = 每帧等待卡:{ $value1 }在2米以下提交({ $value2 }ms),2-8米以下提交({ $value4 }ms)的{ $value3 },8-32米以下提交({ $value6 }ms)的{ $value5 },更长的{ $value7 }({ $value8 }ms);{ $value9 }提交({ $value10 }s of the waits);自上行以来最长的:{ $value11 }ms,{ $value12 }
log-gpu-copystat-waits-for-every-earlier-shader-write-per = 等待较早的每个阴影写法,每帧: { $value1 }用于游戏的屏障组, { $value2 }用于其缓冲屏障; { $value3 }间接命令(在两个缓冲屏障组之间分别发送我们的指令), { $value4 }批次夹子, 以自上次提交以来的记录结束; { $value5 }用于游戏的屏障组, { $value2 }用于其缓冲屏障; 屏障实验{ $value6 }
log-gpu-copystat-waits-for-the-write-trackers-locks-per = 等待每个帧的写入跟踪器锁定,所有线程( 数量, 时间): { $value1 }
log-gpu-cores-a-physical-core-kept-for-the-submitting = 为提交线条单独保存的物理核心,从中除去的任何其他线条(VICTORY_SUBMIT_CORE_ALONE=1)
log-gpu-cores-could-not-pin-submitting-thread-to-dedicated = 无法将提交线索标注到指定核心
log-gpu-cores-cpu-name-1-ms-0-on-the = cpu { $name } { $value1 }ms, { $value2 }%在快速核上: { $value3 }
log-gpu-cores-list-translator-priority-victory-list-priority = 列表翻译优先级 (VICTORY_LIST_PRIORITY )
log-gpu-cores-long-pipelines-are-kept-on-the-fast = 长管保留在快速核心上
log-gpu-cores-no-core-kept-for-the-submitting-thread = 提交线程没有核心保存: 少于6个核心,或者没有 SSMT
log-gpu-cores-no-core-kept-for-the-submitting-thread-2 = 提交线索没有保留核心 : 进程集被拒绝
log-gpu-cores-no-larger-cache-on-a-part-of = 未找到具有更大缓存且包含至少 16 个逻辑处理器的分组，未设置进程亲和性
log-gpu-cores-submitting-thread-placed-on-dedicated-core-victory = 提交线程放置在专用核心(VICTORY_SUBMIT_CORE )
log-gpu-cores-the-pipeline-worker-s-processors-could-not = 管线工人的处理器无法设置
log-gpu-cores-the-process-could-not-be-put-on = 无法将进程设置在更大的缓存处理器上
log-gpu-cores-the-process-is-not-put-on-the = 进程不设置在更大的缓存下的逻辑处理器上(VICTORY_CACHE_CORES=1:它是)
log-gpu-cores-the-process-runs-on-the-logical-processors = 程序运行在更大的缓存下的逻辑处理器、管线制造器、 DirectStorage 和运行时间的背景编译到其他设备上 (VICTORY_CACHE_CORES = 1)
log-gpu-cores-the-process-was-started-with-an-affinity = 进程以亲和面罩开始:没有放置
log-gpu-cores-the-process-was-started-with-an-affinity-2 = 进程以亲和面罩启动: 提交线程没有核心保存
log-gpu-cores-the-runtime-s-background-compiles-run-on = 运行时间的背景编译在半帧上运行 。
log-gpu-cores-the-runtime-s-background-compiles-stay-on = 运行时的背景编译会停留在框架的核心上
log-gpu-cores-the-thread-could-not-be-kept-off = 无法将线程保存在框架的核心上
log-gpu-cores-the-thread-could-not-be-kept-on = 无法将线程保存在快速核心上
log-gpu-cores-the-thread-is-kept-on-the-fast = 线程固定在高性能核心上（VICTORY_FAST_CORES=0 可关闭）
log-gpu-cores-the-thread-s-priority-victory-helper-priority = 线程的优先级 (VICTORY_HELPER_PRIORITY )
log-gpu-descriptor-descriptor-heap = 描述器堆
log-gpu-descriptor-descriptor-records-the-title-copied-into-its = 游戏直接写入描述符堆的记录（VICTORY_HEAP_SYNC=0 可关闭追踪）：每帧 { $value1 } 个堆页变化，检查 { $value2 } 个槽位，镜像 { $value3 } 条新记录，{ $value4 } 条绘制描述符表的新记录留给绘制时处理，{ $value5 } 条先等待绘制。总耗时 { $value6 } ms，其中等待 { $value7 } ms。镜像内容：无视图 { $value8 }，对象 { $value9 }，其他 { $value10 }，采样器 { $value11 }，等待的绘制未发生 { $value12 }。含受保护视图的页 { $value13 }，读取 { $value14 } MB，查询 { $value15 } ms，读取及比较 { $value16 } ms，创建 { $value17 } ms
log-gpu-descriptor-host-copies-made-for-small-unordered-access = 自开始以来,在将观点写入视图堆时,为小型无序存取纹理制作主机副本(VICTORY_UNORDERED_NOW_KB )
log-gpu-descriptor-placed-view-shapes-distinct-values-per-word = 放置视图形状,每个字有不同的值(0个未排序,1-14个资源,15-24个视图的0-9个字,25-28个视图的12-15个字):{ $value1 };最后一个:{ $value2 })
log-gpu-descriptor-raw-twins-of-buffer-views-made-per = 每帧为缓冲区视图创建原始格式副本（VICTORY_RAW_VIEWS=0 可关闭）：{ $value1 } 个，其中 { $value2 } 个起始地址未按 16 字节对齐（{ $value3 } 个为空）
log-gpu-descriptor-the-heaps-records-read-where-they-are = 原位读取描述符堆记录（VICTORY_SYNC_IN_PLACE=1）：每帧 { $value1 } 页，自上次记录以来有 { $short } 页读取不完整
log-gpu-descriptor-writes-of-view-slots-per-frame-victory = 每帧写入视图槽位（VICTORY_SPANS_QUICK=1）：无需修改已放置视图范围 { $value1 } 次，持该范围的锁写入 { $value2 } 次。描述符堆记录按每批 { $value3 } 页处理（VICTORY_SYNC_FINE）
log-gpu-device-a-pipeline-made-from-loose-parts = 已从独立部件创建流水线
log-gpu-device-d3d12-x-device = D3D12.X 设备
log-gpu-device-device-asked-for-a-feature-level-above = 设备请求在我们上面设置一个特性级别
log-gpu-device-device-created-as-an-unknown-interface = 作为未知接口创建的设备
log-gpu-device-device-feature-query-not-implemented = 未执行设备特性查询
log-gpu-device-device-layouts-were-checked-against-checked-version = 设备布局仅对照{ $CHECKED_VERSION }进行检查
log-gpu-device-format-support-asked = 请求格式支持
log-gpu-device-graphics-virtual-memory = 图形虚拟内存
log-gpu-device-list-and-queue-layouts = 命令列表和队列布局
log-gpu-draw-a-decoration-bake-s-source-was-not = 未更新装饰性烘焙的来源:{ $why };{ $text }
log-gpu-draw-a-decoration-bake-s-sources-were-not = a 装饰性烘焙的来源不是标题记忆的所在:在烘焙前更新(VICTORY_BAKE_SOURCES=0:不是)
log-gpu-draw-a-draw-of-the-title-s-decoration = a 游戏装饰烘焙的图纸: 索引所选择的纹理首先被同步上传( VICTORY_BAKE_TEXTURES_MS = 0:不)
log-gpu-draw-a-first-host-texture-was-admitted-just = 显存略超阈值，仍允许首次上传宿主纹理（修复黑脸）
log-gpu-draw-a-list-ran-again-after-its-descriptor = 列表在描述表还原后再次运行
log-gpu-draw-a-shader-reads-a-texture-the-title = 阴影读取游戏填充的纹理
log-gpu-draw-a-shader-takes-the-address-of-a = 着色器取一个缓冲视图的地址,而该视图没有:它读作 0
log-gpu-draw-a-texture-already-on-the-card-is = 显存空间不足，仍更新已在显存中的纹理
log-gpu-draw-a-texture-picked-by-index-changed-after = 按索引访问的纹理上传后发生了未通知的变化，已重新上传
log-gpu-draw-buffer-views-of-the-heap-made-ready = 缓冲视图 堆为按索引选择它们的遮阳器所准备
log-gpu-draw-decoration-bakes-sources-since-the-start = 装饰的源头,从开始
log-gpu-draw-flushed-deferred-texture-stand-ins-before-decoration = 装饰烘烤前冲洗的延时纹理立体
log-gpu-draw-no-host-list-for-synchronous-bake-uploads = 没有同步烘焙上传的主机列表
log-gpu-draw-reflections-stand-in-a-miss-program-whose = 反射站着: 找不到射线图像或深度的错失程序
log-gpu-draw-reflections-stand-in-the-picture-s-depth = 反射站着:图片的深度取自帧表,一个错失程序不读的地方(计算一次)
log-gpu-draw-stand-in-the-depth-place-names-a = 站点:深方位名称为刻度平面;对表格进行另一个深度视图(计算一次)
log-gpu-draw-the-frontend-s-legacy-4k-projection-drawn = 前端的遗产 4K投影 绘制在1440p的目标
log-gpu-draw-the-host-device-went-while-buffer-views = 主机设备在对堆进行缓冲视图时运行
log-gpu-draw-the-host-device-went-while-textures-picked = 主机设备在索引所选择的纹理准备就绪时运行;最后: { $text }
log-gpu-draw-walls-trace-the-frame-s-main-pass = 墙壁跟踪:框主通过剪刀矩形,其弯曲的发送
log-gpu-dxgi-display-mode-reported-to-the-title = 已向游戏报告显示模式
log-gpu-dxgi-display-refresh-rates-reported-to-the-title = 已向游戏报告显示刷新率
log-gpu-dxgi-victory-display-refresh-outside-61-240-ignored = VICTORY_DISPLAY_REFRESH 外部 61. = 240:被忽略
log-gpu-facewatch-face-buffer-the-writes-their-copy-back = 面部缓冲器:写作、复制回和读本的复制件(VICTORY_FACE_WATCH)
log-gpu-facewatch-face-buffers-ranges-the-face-programs-write = 面额缓冲器:将面额程序写入范围,在面额程序上刷新其他副本,以及那些与标题内存不同的程序(VICTORY_FACE_WATCH)
log-gpu-facewatch-the-face-programs-buffers-are-watched-a = 面部程序缓冲器被监视,一个线条一个框架(VICTORY_FACE_WATCH = 1)
log-gpu-faultbook-book-of-faults-not-written = 未写错的书
log-gpu-faultbook-book-of-faults-written = 书写错误
log-gpu-fence-a-blocking-fence-wait-is-still-waiting = 封锁栅栏的等待还在等待中
log-gpu-fence-blocking-fence-wait-gave-up-victory-fence = 屏蔽栅栏等待放弃 (VICTORY_FENCE_WAIT_MS )
log-gpu-fence-blocking-fence-wait-not-met-what-queues = 屏蔽栅栏等待未满足 :现在队列所持的是什么 ,如当前
log-gpu-fence-blocking-fence-wait-without-a-host = 在没有主机的情况下屏蔽围栏等待
log-gpu-fence-fence = 栅栏
log-gpu-fetchmem-fetch-memory-no-memory-to-fetch-what = 获取内存 :没有记忆到FETCH 阴影者给卡片的内存写了什么 : 抓取被跳过,游戏继续; 游戏内存中的字节保持原样,直到下一次抓取棋子
log-gpu-fg-fg-probe-warm-up-over-measuring = FG探测器:暖和度量
log-gpu-fg-rect-fsr-3-frame-generation-generation-rectangle-left = FSR 3 帧生成:生成矩形(左,上,宽,高)
log-gpu-fg-rect-fsr-3-frame-generation-generation-rectangle-switches = FSR 3 帧生成:生成矩形开关
log-gpu-fg-rect-victory-fg-rect-ignored-why = VICTORY_FG_RECT 被忽略:{ $why }
log-gpu-fill-wait-fills-waited-for-under-flights-writes-victory = 填充值在飞行的文字(VICTORY_FILL_WAIT_CHECK)下等待,每帧:{ $value1 }读作,{ $value2 }在等待后相同;{ $value3 }
log-gpu-font-hud-text-renderer-failed = HUD 文本渲染器失败
log-gpu-frame-frame-interval = 帧间隔
log-gpu-frame-frame-interval-of-ours-in-place-of = 帧间隔
log-gpu-frame-frame-pacing-times-between-frame-beginnings-bands = 帧间距:离帧起始点之间的时间(波段<12,<20,<28,<38,<55,<70,更多ms)
log-gpu-frame-frame-wait = 边框等待
log-gpu-frame-frame-waits-in-the-last-5-s = 框在最后5s:{ $list }中等待
log-gpu-frame-log-cannot-create-frame-csv = 无法创建框架 CSV
log-gpu-frame-victory-frame-interval-ms-expected-milliseconds-from = VICTORY_FRAME_INTERVAL_MS : 0 毫秒至 1000 秒; 游戏间隔保留
log-gpu-frame-victory-frame-interval-us-frame-interval-overridden = 已通过 VICTORY_FRAME_INTERVAL_US 覆盖帧间隔
log-gpu-fsr-fidelityfx-could-not-drain-generation-keeping-its = FidelityFX不能耗尽发电量;保持其环境活力
log-gpu-fsr-fidelityfx-frame-generation-signed-sdk-libraries-loaded = FidelityFX 框架生成: 已签名的 SDK 库已装入
log-gpu-fsr-fsr-3-frame-generation-destroyed-the-diagnostic = FSR 3 帧生成:摧毁诊断的互换链上下文
log-gpu-fsr-fsr-3-frame-generation-fidelityfx-did-not = FSR 3 帧生成:FidelityFX没有制作互换链;像以前一样制作,帧生成关闭
log-gpu-fsr-fsr-3-frame-generation-fidelityfx-swap-chain = FSR 3 帧生成: FidelityFX 互换链创建失败
log-gpu-fsr-fsr-3-frame-generation-its-context-goes = FSR 3 帧生成:其上下文与互换链的缓冲
log-gpu-fsr-fsr-3-frame-generation-its-context-is = FSR 3 帧生成:其上下文再次用于其他尺寸
log-gpu-fsr-fsr-3-frame-generation-its-context-was = FSR 3 帧生成:其上下文已退役,用于放映电影
log-gpu-fsr-fsr-3-frame-generation-its-context-was-2 = FSR 3 帧生成:其背景制作
log-gpu-fsr-fsr-3-frame-generation-its-context-was-3 = FSR 3 帧生成:没有制作其上下文;演示文稿保持平整
log-gpu-fsr-fsr-3-frame-generation-our-swap-chain = FSR 3帧生成:我们的互换链是FidelityFX的帧内插互换链
log-gpu-fsr-fsr-3-frame-generation-stays-off-dlss = FSR 3 帧生成停止: DLSS 帧生成运行于此卡
log-gpu-fsr-fsr-3-frame-generation-streamline-s-dxgi = FSR 3 帧生成:Selectline的DXGI工厂被拒绝;与本土工厂重试
log-gpu-fsr-fsr-3-frame-generation-switched = FSR 3 帧生成切换
log-gpu-fsr-fsr-3-frame-generation-the-display-swap = FSR 3 帧生成:显示互换链是通过Sevenline的DXGI厂创建的
log-gpu-fsr-fsr-3-frame-generation-the-swap-chain = FSR 3 帧生成:互换链没有 IDXGISwapChain3
log-gpu-fsr-fsr-3-frame-generation-why-it-stays = FSR 3 帧生成: { $why }; 保持关闭
log-gpu-fsr-fsr-4-frame-generation-fidelityfx-confirmed-generator = FSR 4 帧生成:FidelityFX确认的发电机供应商 4.0.2
log-gpu-fsr-fsr-4-frame-generation-fidelityfx-confirmed-swap = FSR 4 帧生成:FidelityFX确认互换链供应商 4.0.0
log-gpu-fsr-fsr-4-frame-generation-no-matching-velocity = FSR 4 帧生成:没有匹配的速度-通过相机; 使用普通的礼物
log-gpu-fsr-fsr-4-frame-generation-only-the-donor = FSR 4 框架生成:只支持捐助方的SDR互换链格式;使用普通的礼物
log-gpu-fsr-fsr-4-frame-generation-proxy-presentation-counters = FSR 4 帧生成:代理演示台
log-gpu-fsr-fsr-4-frame-generation-the-adapter-does = FSR 4 帧生成:适配器不同时曝光4.0.2 生成器和4.0.0互换链;使用普通的显示器
log-gpu-fsr-fsr-4-frame-generation-the-created-generator = FSR 4 帧生成: 创建的生成器未确认提供者 4. 0.2; 使用普通的显示器
log-gpu-fsr-fsr-4-frame-generation-the-created-proxy = FSR 4 帧生成: 创建的代理未确认提供者 4. 0. 0; 使用普通的提交
log-gpu-gaps-graphics-queue-gap-window-microseconds = 图形队列空白窗口( 微秒)
log-gpu-gpudetile-the-texture-detile-shader = 纹理分解着色器: { $value1 }
log-gpu-gpudetile-title-textures-are-detiled-on-the-card = 在 GPU 上重排游戏的纹理数据（VICTORY_GPU_DETILE）
log-gpu-gpudetile-title-textures-made-from-now-on-are = 标题纹理自今以后是脱落的{ $value1 }(VICTORY_GPU_DETILE=备选案文)
log-gpu-gpudetile-victory-gpu-detile-the-detile-shader-could = VICTORY_GPU_DETILE : 无法制作出减压着色器;在PC上去除纹理
log-gpu-heap-hooks-heap-hooks-a-view-heap-that-does = 堆钩子:没有在64 KiB上开始的视图堆,与以前的页面同步
log-gpu-heap-hooks-heap-hooks-a-write-into-the-hooked = 堆式钩子:写到钩式视图堆中,没有钩子带走{ $through };过程停止(VICTORY_HEAP_HOOKS=1:钩上这个写手,或关掉钩子)
log-gpu-heap-hooks-heap-hooks-another-placed-view-heap-synced = 堆钩: 另外一个放置的视图堆,按其页面同步 。
log-gpu-heap-hooks-heap-hooks-off-for-this-executable-the = 堆钩:对于此可执行文件, 视图堆按其页面同步( VICTORY_HEAP_HOOKS = 1)
log-gpu-heap-hooks-heap-hooks-the-hooked-view-heap-went = 堆的钩子: 被勾住的景色堆
log-gpu-heap-hooks-heap-hooks-the-title-s-stores-into = 堆栈钩:游戏的存储到其视图中 堆栈被钩;堆栈的内存被保护,没有钩钩的书写被追踪(VICTORY_HEAP_HOOKS;VICTORY_HEAP_HOOKS_STRICT = 1 停止那里的进程)
log-gpu-heap-hooks-heap-hooks-the-title-s-view-heap = 堆钩:游戏的视图堆由它迷上作家的笔记而不是其页面同步;其内存保持不变(VICTORY_HEAP_HOOKS )
log-gpu-heap-hooks-heap-hooks-the-writers-trace-could-not = 堆的钩子: 无法写入作者的踪迹
log-gpu-heap-hooks-heap-hooks-victory-heap-hooks-1-not = 堆起的钩子(VICTORY_HEAP_HOOKS=1):不工作,游戏的商店没有上钩(发射器的日志说原因)
log-gpu-heap-hooks-heap-hooks-victory-heap-hooks-1-per = 每个框的长钩(VICTORY_HEAP_HOOKS=1): 取下{ $value1 }记录,{ $value2 }无记录,{ $value3 }还原; { $value5 }运行中的{ $value4 }块,{ $value6 }取用; { $value7 }被再次守卫,{ $value8 }被他人更改范围; { $value9 }记录,{ $value10 }标题副本进入堆; { $value11 }方法找到我们的观点,{ $value12 }没有; { $value13 }块告诉表
log-gpu-heap-hooks-heap-hooks-writes-no-hook-took-1 = 堆起的钩子:写无钩子,每帧取用和追踪{ $value1 }(VICTORY_HEAP_HOOKS_STRICT=1:停止):{ $writers }
log-gpu-heap-marks-the-heaps-records-asked-for-at-the = 游戏提交时同步描述符堆记录（VICTORY_HEAP_SYNC_AT_SUBMIT=1）：提交线程每帧在 { $value1 } ms 内等待 { $value2 } 次准备操作。提交时请求 { $value3 } 轮，提前请求已完成的准备 { $value4 } 次，准备阶段请求 { $value5 } 次，无同步标记 { $value6 } 次，写入描述符堆内存的准备 { $value7 } 次
log-gpu-hlsl-name-compiled-by-dxc = { $name }:由DXC汇编
log-gpu-hlsl-name-dxc = { $name }: DXC: { $value1 } (中文(简体) ).
log-gpu-hlsl-name-dxc-failed-too-victory-dxc-names = { $name } : DXC 也失败 (VICTORY_DXC names dxcompiller.dll 或它的文件夹)
log-gpu-hlsl-name-entry-compiled-by-dxc-as-six = { $name }({ $entry }):由DXC编为{ $six }.
log-gpu-hlsl-name-entry-dxc-failed-too-victory-dxc = { $name }({ $entry }): DXC 也失败(VICTORY_DXC names dxcompiller.dll 或其文件夹)
log-gpu-hlsl-name-entry-target-the-system-s-hlsl = { $name } ({ $entry }, { $target }): 系统的HLSL编译器拒绝了它({ $value1 }); 尝试 DXC
log-gpu-hlsl-name-the-system-s-hlsl-compiler-refused = { $name } : 系统的 HLSL 编译器拒绝了它( { $value1 } ); 尝试 DXC
log-gpu-hooks-the-timeline-s-wrappers-are-in-victory = (VICTORY_TIMELINE ) 时间线的包装符在(VICTORY_TIMELINE )
log-gpu-host-a-pipeline-enables-the-depth-bounds-test = a 管线可以进行深度界限测试,东道主GPU不支持:其绘图通过每深度
log-gpu-host-a-placed-texture-view-makes-older-views = 放置的纹理视图会让其他内存stale 的旧观点变旧
log-gpu-host-a-present-shown-at-once-was-refused = 一次显示的礼物被拒绝;在下一次刷新时显示运行的其余部分
log-gpu-host-a-present-was-refused-logged-once = 一份礼物被拒绝(登录一次)
log-gpu-host-a-wait-for-landings-found-the-line = a 等待着陆发现线路是空的,它的等待没有满足; 放弃( 以闲置等待计算)
log-gpu-host-an-upload-buffer-refused-for-want-of = 部件解禁后, 上传缓冲器因缺少内存而被拒绝( 0x8007000E)
log-gpu-host-asked-early-by-a-thread-of-its = 按每个框架的线程提前询问: { $value1 }件2 MiB, { $value2 }ms( VICTORY_ASK_EARLY )
log-gpu-host-bytes-of-submissions-own-sent-up-per = 提交材料的字节按帧排列(VICTORY_SEND_OWN):{ $value1 }XX MB在{ $value2 }运行,{ $value3 }字以散块表示;{ $value4 }米从CPU侧取出.
log-gpu-host-cannot-present-this-format = 无法显示此格式
log-gpu-host-cannot-present-this-format-without-the-compositor = 没有堆肥符, 无法显示此格式
log-gpu-host-card-memory-shaders-use-every-frame-kept = 自开始以来,卡片内存遮蔽器在纹理(VICTORY_RESIDENCY_HIGH)之前使用卡片上保存的每个框架:{ $n }分配,{ $value1 }拒绝
log-gpu-host-card-memory-the-cpu-maps = 纸卡内存 CPU 地图
log-gpu-host-could-not-record-display-composite-presenting-the = 无法记录显示复合材料; 显示基准平面
log-gpu-host-could-not-record-the-single-plane-draw = 无法记录单平面图; 框架未显示
log-gpu-host-cpu-mirrors-in-pageable-process-memory = CPU可调用进程内存中的镜像
log-gpu-host-crash-tracing-asked-for-and-not-there = 请求而不是那里进行崩溃跟踪:没有设备删除的数据设置
log-gpu-host-crash-tracing-on-device-removed-data = 运行崩溃跟踪( 已删除的数据)
log-gpu-host-cs-defragheap-computerelocations-counters = CS_ DefragHeap_计算机迁移计数器
log-gpu-host-cs-defragheap-computerelocations-counters-no-device-to = CS_ DefragHeap_Compute 迁移计数器,没有读取等待的设备
log-gpu-host-cs-defragheap-computerelocations-since-start = CS_ DefragHeap_计算机迁移自启动以来
log-gpu-host-d3d12-text = D3D12: { $text } (中文(简体) ).
log-gpu-host-d3d12createdevice-selected-adapter-fl-12-0-id3d12device = D3D12CreateDevice( 选定的适配器, FL 12_ 0, ID3D12Device) 失败
log-gpu-host-device-removed-data = 设备删除数据 { $value1 }
log-gpu-host-display-output-compositing-the-planes-an-overlay = 显示输出: 堆肥飞机( 覆盖, 或部分飞机或屏幕上的地方)
log-gpu-host-dropped-1-frame-without-a-host-pipeline = 因缺少宿主管线，每帧跳过 { $value1 } 次绘制或调度：{ $why }
log-gpu-host-dxgi-did-not-identify-the-warp-adapter = DXGI未将 WARP 适配器识别为软件; 拒绝设备
log-gpu-host-exact-texture-refreshes-uploads-before-a-bake = 准确的纹理刷新(在烘焙前加载),发现标题内存正在重新映射,每个帧:{ $read }通过内核全文读取而不等待,{ $waited }等待(一页没有) (VICTORY_EXACT_NO_WAIT=0:全部等待)
log-gpu-host-fetched-pieces-checked-per-frame-victory-fetch = 每个帧(VICTORY_FETCH_CHECK):{ $value1 },其中{ $value2 }不是其飞行的终点(在后来的飞行中被捕获,或标题字节同时上升);{ $value3 }在再次获取时被发现完整.
log-gpu-host-fills-made-beside-submissions = 提交材料之后填充的
log-gpu-host-fills-of-upload-memory-that-wait-for = 填充等待航班的上传内存,在提交材料(VICTORY_TEAM_FAST=1)旁边进行.
log-gpu-host-first-frame-presented = 第一个框架
log-gpu-host-first-host-textures-admitted-just-over-the = 过去5秒中,第一主机纹理刚刚在房间线上被接纳:{ $first_full };第一升空室决定:{ $allow }允许,{ $explicit }以明确的字节限制拒绝,{ $no_memory }没有内存信息,{ $allowance_off }有减值备抵,{ $filled }在纹理-复制上限,{ $whole }在整卡预算.
log-gpu-host-frame-memory-sample = 帧内存样本
log-gpu-host-frame-times-frames-in-seconds-1-s = 帧数:{ $value1 } 帧数为{ $seconds } s({ $lost }未保留):最短的{ $value2 }ms,中位数为{ $value3 },最长的{ $value4 };每个(0.1ms):{ $value5 }
log-gpu-host-frame-times-frames-median-1-ms-p95 = 帧数: { $value1 }帧,中位数 { $value2 }ms, p95 { $value3 }, p99 { $value4 }, 最长的{ $value5 }; { $value6 } 超过50ms, { $value7 } 超过100ms.
log-gpu-host-gpu-based-validation-on = GPU -基于
log-gpu-host-host-copies-in-the-card-s-memory = 该卡内存的复制件: { $value1 } 复制件 { $value2 } MB ,其字节来自{ $value3 } MB 之前;按帧: { $value4 } MB 以{ $value5 } 范围发送, { $value6 } 片段与卡片相比,其中 { $value7 } 被获取( { $value8 } MB), 并且还有 { $value9 } 等待卡片( { $value10 }ms).
log-gpu-host-host-d3d12-device-ready = 主机 D3D12 设备准备就绪
log-gpu-host-host-depth-bounds-support = 主机深度边框支持
log-gpu-host-host-descriptor-heap = 主机描述器堆
log-gpu-host-host-descriptor-heap-made-null = 主机描述器堆成无效
log-gpu-host-host-descriptor-heap-not-made-null = 主机描述器堆未变为无效
log-gpu-host-host-device-on-the-card-the-monitor = 显示器在卡上安装的主机设备,否则是存储器最多的设备( VICTORY_ADAPTER names another)
log-gpu-host-host-device-on-the-software-adapter-warp = 软件适配器上的主机设备( WARP)
log-gpu-host-host-graphics-state = 主机图形状态
log-gpu-host-host-mesh-pipeline = 宿主网格着色流水线已就绪
log-gpu-host-host-mesh-shader-support = 主机网格阴影支持
log-gpu-host-host-pipeline = 宿主管线已就绪
log-gpu-host-host-pipeline-refused-with-the-rectangle-geometry = 宿主拒绝了带矩形几何着色阶段的管线
log-gpu-host-host-shader-model = 主机阴影模型
log-gpu-host-host-shader-model-below-6-6-no = 6.6以下的主机着色器模型:这里无法运行翻译着色器 。在 Windows 10 上, “vitory play ” 获取 Microsoft 较新的 Direct3D 12 运行时间 (D3D12\D3D12 Core.dll atin victory.exe);否则更新图形驱动程序
log-gpu-host-host-submission-not-waited-for = 未等待主机提交
log-gpu-host-host-view-heap-capped-at-size-fitted = 宿主视图描述符堆上限为 { $size } 个槽位（游戏 { $fitted } 个，动态 { $extra } 个），超出 { $fitted } 的视图索引会指向空槽位
log-gpu-host-host-view-heaps-hold-views-views-view = 宿主视图描述符堆可容纳 { $views } 个视图。着色器的越界索引会指向末尾的空槽位
log-gpu-host-host-wave-lanes = 主机波道
log-gpu-host-indirect-mesh-dispatches-the-largest-group-count = 间接网点发送:最大的组数要求{ $mesh_largest }(运行:最多65535次),每帧请求{ $mesh_groups }组;{ $refused }间接记录一个框架空空,因为其列表预算不足(2^27),最大成本为{ $biggest }(0:低于2^22).
log-gpu-host-joined-submissions-cut-before-a-part-that = 在等待飞行的某一部分之前剪切的合并提交件,每帧(VICTORY_CUT_WAITING=1):{ $value1 }
log-gpu-host-made-aside = 暂时搁置
log-gpu-host-makewindowassociation-no-alt-enter-failed = Make Window 协会( NO_ ALT_ ENTEER) 失败
log-gpu-host-memory-now-committed-mb-the-card-s = 现为:已承付的{ $value1 } MB,该卡自己的{ $value2 } MB,使用预算为{ $value3 } MB,PC与使用中的{ $value4 } MB共享.
log-gpu-host-mesh-signature-link-failed = mesh 签名链接失败
log-gpu-host-new-card-memory-waited-for-until-it = 新卡片内存等待映射(VICTORY_WAIT_RESIDENT = 0: not),自开始以来:{ $n }倍,{ $value1 }米,最长的{ $value2 }米.
log-gpu-host-new-host-lists-for-the-title-s = 游戏列表的新主机列表按框架未打开(VICTORY_FRESH_OPEN = 0:一次关闭): { $open }, { $kept } 游戏的重置器找到这些列表, 并且没有任何可撤销之处, { $closed } 毕竟已关闭
log-gpu-host-new-memory-asked-to-be-resident-where = 新内存被要求居住于生成地点(VICTORY_RESIDENT_LATER=1),自开始以来:{ $value1 }次,{ $value2 }米请求;等待描述槽{ $n }次,{ $value3 }米随绘图,最长的{ $value4 }米;排队等待卡{ $value5 }次.
log-gpu-host-new-memory-not-waited-for-until-it = 新的记忆不等待到它映射出来
log-gpu-host-new-memory-waited-for-victory-wait-resident = 新记忆等待(VICTORY_WAIT_RESIDENT = 0: not),自开始以来:{ $n }次,{ $value1 }米,最长的{ $value2 }米
log-gpu-host-no-buffer-in-card-memory-the-cpu = 在卡片内存中没有缓冲器 CPU 地图
log-gpu-host-no-copy-queue-what-shaders-wrote-to = 没有复制队列:在绘图队列中获取阴影给卡片内存所写的内容
log-gpu-host-no-descriptor-heap-for-a-depth-plane = 对双层深层飞机没有描述
log-gpu-host-no-enqueuemakeresident-new-memory-is-waited-for = 无 Enqueue Make 驻留: 正在等待新记忆的生成地点
log-gpu-host-no-event-for-the-thread-that-settles = 解决前面发送的提交事项的线索没有事件
log-gpu-host-no-fence-for-fills-beside-submissions-they = 除呈文外,没有栅栏可供填充,他们象以前一样等待。
log-gpu-host-no-free-dynamic-descriptor-slots-a-table = 没有自由的动态描述槽 : 表格没有制作
log-gpu-host-no-heap-to-make-views-in-they = 无法在下列文件中发表意见:
log-gpu-host-no-host-copies-in-the-card-s = 在卡片的记忆中没有主机副本: 无法进行比较
log-gpu-host-no-host-d3d12-device-command-lists-will = 没有主机 D3D12 设备; 命令列表不会运行
log-gpu-host-no-host-descriptor-heap = 没有主机描述符堆
log-gpu-host-no-host-list-for-a-prelude = 没有前奏的主机列表
log-gpu-host-no-host-pipeline-reason-logged-once = 无可用的宿主流水线：{ $reason }（仅记录一次）
log-gpu-host-no-host-view-heap = 无法创建宿主视图描述符堆
log-gpu-host-no-pipeline-to-draw-a-depth-plane = 没有管线从它的双子中引出深空: 这样的飞机保持原状
log-gpu-host-no-read-back-buffer = 没有回读缓冲器
log-gpu-host-no-rectangle-geometry-stage = 没有矩形几何阶段
log-gpu-host-no-shared-buffer = 无共享缓冲
log-gpu-host-no-swap-chain = 无互换链
log-gpu-host-no-thread-for-fills-beside-submissions-they = 在提交文件之后没有填充线程 。
log-gpu-host-no-thread-for-the-card-s-clock = 卡片的时钟没有线程 : 框线的闲置时间停留 0
log-gpu-host-no-thread-to-settle-submissions-sent-ahead = 没有线索可以解决前面发送的呈件:它们通过随后的调用得到解决
log-gpu-host-no-unordered-access-buffer = 无无序访问缓冲器
log-gpu-host-no-upload-buffer = 没有上传缓冲
log-gpu-host-no-window-of-the-title-s-among = 我们之间没有游戏的窗口: 向第一个有客户区(如果有的话) 显示
log-gpu-host-of-the-title-memory-read-wait-per = 游戏内存改为:按框,按原读:{ $value1 }(总共为{ $value2 },按原读为{ $value3 })
log-gpu-host-of-the-waiting-for-the-card-in = 以和解形式等待卡片的,按框架排列:同步提交或现成{ $value1 }ms,卡片运行了{ $value2 },等待内存值{ $value3 },标题内存在阴影下更改了{ $value4 },标题内存读作{ $value5 },我们{ $value6 }的一个步骤,在空中列出{ $value7 },管道下方写作{ $value8 },屏蔽栅栏等待{ $value9 },没有自己的位置:{ $value10 }和{ $value11 }(降落在以上地点以外的一个等待;它们被计算为总数,但直到现在从未命名)
log-gpu-host-our-passes-over-copies-in-the-card = 我们通过卡片内存的拷贝:{ $passes } 散件在发送范围后超过{ $pieces } 的片段(VICTORY_CARD_REHASH_RUNS = 1 加入它们:现在为{ $value1 } ),{ $compares } 比较的片段;{ $wc_left } MB 声明用卡片上留下的书写组合内存(VICTORY_WC_NO_BACK),{ $gpu_ro_left } MB 声明用GPU-只读内存剪辑(VICTORY_GPU_RO_SKIP).
log-gpu-host-pixel-signature-link-failed = 像素签名链接失败
log-gpu-host-placed-texture-view-not-mirrored-null-resource = 放置未反射的纹理视图( null): 资源 { $resource }, 视图 { $value1 }
log-gpu-host-placed-texture-views-writes-of-another-view = 放置纹理视图: { $value1 } 写下另一个纹理视图的插槽(它保留了旧视图,直到新视图被制作) 。
log-gpu-host-present = 当前
log-gpu-host-present-budget-window-window-intervals-elapsed-ns = 目前预算:窗口={ $window }间隔={ $value1 }通过_ns ={ $value2 }通过_60hz ={ $value3 }通过_30hz ={ $value4 }尝试={ $value5 }拒绝_尝试={ $value6 } 重审={ $value7 }接受={ $value8 }地位={ $value9 }失败={ $value10 }
log-gpu-host-present-intervals-ns-window-window-samples = 当前间隔ns:窗口={ $window }XX{ $samples }
log-gpu-host-presenting-to-a-window = 向窗口显示
log-gpu-host-refreshes-among-the-steps-per-frame-flushes = 在每一帧的步数中刷新,冲数很多: { $value1 }ms 筛选, { $value2 } 询问在 { $value3 } 范围前方的书写表, { $value4 } 复制在线条上( VICTORY_FLUSH_SIFT是 { $value5 } )
log-gpu-host-refreshes-in-front-of-submissions-per-frame = 每个框架在提交材料前刷新:{ $value1 }ms 筛分,{ $value2 }在{ $value3 }范围前询问书写表,{ $value4 }在线条上复制(VICTORY_FRONT_SIFT是{ $value5 })
log-gpu-host-root-signature = 根签名: { $value1 }
log-gpu-host-screenshot-not-taken-no-read-back-buffer = 未拍摄的截图:无回读缓冲
log-gpu-host-shader-view-of-a-depth-stencil-texture = 深层纹理的阴影视图
log-gpu-host-slots-of-textures-made-while-lists-sent = 运行前发送清单时的纹理槽,运行后显示(VICTORY_SHOW_NEW_LATER=1),自启动以来:{ $value1 }
log-gpu-host-slots-shown-after-their-texture-s-upload = 其纹理上传后显示的插槽(VICTORY_SHOW_AFTER=1),自开始以来: { $n }, { $value1 } 帧在被请求后,是最长的{ $most };同时中性纹理在{ $value2 }中; { $value3 }到那时没有再显示.
log-gpu-host-slots-that-showed-a-texture-and-were = 自开始以来,显示纹理并与另一个纹理一起写入的插槽:其他地方的{ $value1 }、另一个大小的{ $value2 }、另一个尺寸的{ $value3 }、另一个尺寸的{ $value4 };其中的{ $value5 }保持显示的同步(VICTORY_KEEP_SHOWN); 移动的检查:{ $value6 }和相同的字节保持,{ $value7 }和其他字节显示为中性(VICTORY_KEEP_SHOWN = 检查)
log-gpu-host-slots-that-went-on-showing-another-texture = 自开始以来,一直显示另一个纹理的插槽:在{ $value1 }别处的同一种插槽中,有新插槽的字节,有{ $value2 }其他插槽的,不知道{ $value3 };在其他插槽中,有{ $value4 }、{ $value5 }、{ $value6 }
log-gpu-host-slow-host-list = 慢速主机列表
log-gpu-host-slow-host-submission = 缓慢提交主机
log-gpu-host-slow-list-command-ms-1-ms-op = 慢列表命令, { $ms }ms: { $op }
log-gpu-host-slow-relay-fence-wait = 慢继电器栅栏等待
log-gpu-host-slow-relay-landing = 缓慢的中继着陆
log-gpu-host-slow-retirement = 缓慢退休
log-gpu-host-stopped-writing-frame-csv = 停止写入框架 CSV
log-gpu-host-submissions-are-sent-by-a-thread-of = 提交材料是自行发送的,下一份同时提交(VICTORY_SUBMIT_SPLIT )
log-gpu-host-submissions-are-sent-to-the-card-without = 将提交文件发送给卡片,无需等待(VICTORY_LATE_WAIT=1)
log-gpu-host-submissions-sent-ahead-not-waited-for = 未等待提前送交的划界案
log-gpu-host-swap-chain-frames-shown-as-soon-as = 互换链:提交后立即显示框架(VICTORY_TEARING=0:在下一次刷新时)
log-gpu-host-swap-chain-has-no-parent-factory-alt = 互换链没有母厂; Alt+Enter未取自 DXGI
log-gpu-host-swap-chain-not-resized = 互换链未调整大小
log-gpu-host-sweeps-behind-flights = 在飞行后进行扫荡
log-gpu-host-texture-refreshes-per-frame-all-threads-all = 每个帧的纹理刷新,所有线程:{ $all }ms,其中{ $own }ms等待纹理的还有另一个线程在刷新,{ $asking }ms要求写表和守护者,{ $still }ms等待标题内存静止(运行时间重映射);其余是读,散,解.
log-gpu-host-texture-refreshes-that-did-not-wait-for = 未等待标题内存静止的纹理刷新,按帧(VICTORY_TEXTURE_NO_WAIT=1):{ $through }通过内核读取,{ $left }留待下一次刷新(没有一页),{ $filled }先从该页面填充(VICTORY_TEXTURE_FILL=0:留空),其中的{ $short }少于被映射(再次查看).
log-gpu-host-textures-picked-by-index-served-for-the = 过去5秒中首次使用指数所选择的纹理:{ $value1 }在初看时使用,{ $value2 }帧在到期后使用({ $value3 }最多:通行证本身的迟到),{ $value4 }在内存未找到后使用,{ $value5 }帧在写完后使用({ $value6 }最多)
log-gpu-host-textures-picked-by-index-the-queue-queued = 索引所选择的纹理; 队列:{ $queued }位,{ $due }位,其中到期的纹理(最古老但尚未上传的{ $oldest }框前),{ $away }等其内存,部分上传的{ $partly },{ $again }整段上传并等待再次查看;自开始以来:{ $value1 }位,已经由通过表格阅读的图片上传的图片,{ $value2 }写表(一些框后),{ $value3 }位,通过表格阅读的图片,{ $parts }上传的纹理并非全部上传的纹理({ $tails },没有第一页),{ $same }看没有找到更多的图片;{ $value4 }位,由那里其他记忆的较新的视图制作,{ $value5 }的内存图分布范围,未映射或写在纹理视图下({ $value6 }从历史上删除),{ $value7 }位,他们到期的图片,{ $value8 }发现未映射的图片,无纹理,
log-gpu-host-the-card-s-clock-per-frame-nothing = 该卡每帧的时钟:我们没有排队的{ $idle }ms(该卡大约为{ $value1 }%忙于此数),提交线运行时的{ $behind }ms(该卡闲于我们身后),其余外加标记的提交工作;提交线则站着等待该卡的{ $stood }ms.
log-gpu-host-the-driver-s-shader-cache-could-not = 无法关闭驱动程序的阴影缓存
log-gpu-host-the-heaps-records-begun-as-a-submission = 在提交材料时开始的记录按帧(VICTORY_HEAP_SYNC_FIRST=1):{ $first },{ $again }在等待飞行后再次开始
log-gpu-host-the-pass-over-textures-picked-by-index = 过去5秒内,通过索引所选择的纹理传递:{ $all }ms, 总共 { $looks }ms, 重新查看整个上传的插槽; { $mapped }ms, 询问纹理内存的图象是什么; { $same }ms, 询问主机拷贝是否保存了内存; { $made }ms, 制作主机拷贝(创作和居住); { $views }ms, 制作插槽视图; { $staged }ms 进行上传; { $value1 }ms 其余;自开始上传: { $value2 }纹理, { $value3 } MB
log-gpu-host-the-pass-over-textures-picked-by-index-3 = 按索引、其部分在最后5秒钟中选择的纹理的传递: 显示的插槽:一次制作的{ $value1 }ms({ $made }),上传后显示的{ $value2 }ms({ $after }),翻转的{ $value3 }ms({ $flipped }),没有更新的:主机对纹理的{ $value4 }视图写作,没有纹理的{ $value5 },主机自己的纹理{ $value6 },翻转的{ $value7 };在循环前: { $due_by_memory } 制作槽,翻转的{ $remade }ms,翻转的{ $due_list }m 取到期的槽,其他的{ $value8 }ms
log-gpu-host-the-pass-over-the-heap-s-views = 横跨每帧堆的视图: { $value1 }ms 查看空档, { $value2 } 其副本的跨度和刷新, { $value3 } 纹理; 记录后面的前两段( VICTORY_HEAP_PASS_ASIDE), { $value4 }ms 等待列表的关闭( 或提交)
log-gpu-host-the-relay-per-frame-victory-relay-1 = 每一帧的中继(VICTORY_RELAY=1):{ $value1 }航班降落在{ $value2 }着陆时,在提交线条旁复制回机;该线条等待{ $value3 }ms的卡片,无物着陆,{ $value4 }ms的卡片取回,并且是{ $value5 }ms的着陆时间(帧线的"复制回机"是它的时间;上面的"settles"是它的其他线条的等待时间).
log-gpu-host-the-sending-thread-s-part-of-the = 发送线程按帧(VICTORY_SUBMIT_SPLIT):{ $value1 }ms 记录卡片内存中高达拷贝的内容,{ $value2 }ms 直至堆记录完成(以及之后的插槽),{ $value3 }ms 将列表放入队列
log-gpu-host-the-swap-chain-s-buffers-were-made = 互换链的缓冲器被再次用于另一个大小或格式
log-gpu-host-the-system-changed-the-budget-of-the = 该系统将卡片内存的预算从{ $value1 } MB改为{ $value2 } MB(框架为{ $value3 });在最后看来,卡片中的{ $value4 } MB和PC共享内存中的{ $value5 } MB都在使用中.
log-gpu-host-the-thread-that-sends-prepared-submissions-per = 发送已准备好的提交材料的线程,按框架(VICTORY_SUBMIT_SPLIT): { $value1 }发送,它工作了{ $value2 }ms,其中{ $value3 }等待着陆;其他提交材料等待了{ $value4 }mss等待着陆。
log-gpu-host-title-buffer-copies-at-their-place-in = 标题缓冲复制件在列表中的位置,按帧排列(VICTORY_COPIES_IN_PLACE): { $value2 } KB中的{ $value1 },其中{ $value3 }出自遮蔽物的写法; { $value4 }出自遮蔽物的纹理; { $constants }常数已就位; { $value6 }填充了一个复制件的字节(VICTORY_FORWARD_PLACED = { $value7 }) .
log-gpu-host-title-buffer-copies-recorded-per-frame-copies = 每个框架记录的标题缓冲副本:{ $copies },其中{ $joined }继续沿用以前的版本(VICTORY_JOIN_COPIES=1与它一起制作这一份副本:现在为{ $value1 })
log-gpu-host-title-bytes-put-in-under-flights-shader = 标题字节在飞行阴影下按帧写(VICTORY_LATE_WAIT = 2):查看的{ $pages }页,{ $runs }更改运行,{ $value1 } MB
log-gpu-host-title-slot-past-the-host-heap = 标题槽通过主机堆
log-gpu-host-two-plane-composer-not-made-after-resize = 缩放后不制作的双平面作曲; 仅显示基准平面
log-gpu-host-two-plane-composer-not-made-showing-base = 未制作双平面作曲; 仅显示基准平面
log-gpu-host-unordered-access-view-of-a-depth-texture = 深度纹理的无序访问视图
log-gpu-host-victory-dynamic-slots-capped-within-portable-views = VICTORY_DYNAMIC_SLOTS 封顶在 PORPALLEF_VIEWS 内,以保留所有权描述槽
log-gpu-host-victory-gpu-ro-check-gpu-compare-saw = VICTORY_GPU_RO_CHECK: GPU 比较 GPU - 仅读区域内所见变化的字节
log-gpu-host-video-memory-as-the-system-counts-it = 系统计算时的视频内存 { $when }:卡片本身:预算 { $value2 } MB, 使用 { $value3 } MB, { $value4 } MB, { $value5 } MB, 保留 PC与卡片共用:预算 { $value6 } MB, 使用 { $value7 } MB, { $value8 } XX MB 仍然可以保留, { $value9 } MB 保留 (无层保留)
log-gpu-host-waits-for-landings-given-up-with-nothing = 等待着陆,无物可降落:{ $idle } 启动以来
log-gpu-host-walls-trace-a-read-back-lands-in = 墙壁跟踪:产权记忆中的复读土地
log-gpu-host-what-shaders-wrote-is-copied-back-by = 在提交线条(VICTORY_RELAY = 1)旁边的一条线条复制了阴影子所写的内容
log-gpu-host-what-shaders-wrote-put-into-title-memory = 树荫器将哪些内容输入每个框架的标题内存(VICTORY_EXACT_BACK):{ $value1 }作品在{ $value2 }中写作,{ $value3 } MB;{ $value4 }作品在空隙中加入.
log-gpu-host-when-the-host-device-went = 当主机设备运行时: { $value1 }
log-gpu-host-write-back-scratch-default = 写回抓取默认值
log-gpu-host-write-back-upload-buffer-failed-falling-back = 回写上传缓冲失败; 掉回上传堆
log-gpu-host-write-back-upload-memory-unsupported-using-upload = 不支持回写上传内存; 使用上传堆
log-gpu-host-write-watch-askings-of-a-millisecond-or = 写表请求毫秒或以上: { $value1 } a 帧, { $value2 }ms a 帧; 最长请求 { $value3 }ms
log-gpu-host-writes-behind-the-guards-since-the-start = 自开始以来:{ $writes } DirectStorage按标题绘制的地址写成物理页({ $value1 } MB); { $guarded }守卫64个主机副本的基B区块位于其下方({ $value2 }); { $plain }读到完好的地址({ $value3 }); { $kept }在纹理视图下为纹理通行证保留的范围({ $dropped }掉); { $slots }插槽所持有的字节,{ $uploaded }在书写前上传({ $value4 }): (VICTORY_PAGE_WRITES:未设置的或打开被守卫的区块,只有0个计数,1个插槽,全部)
log-gpu-hot-hot-ab-segment-frames-median-median-1 = hot-ab: 区段 { $value1 }({ $value2 }) 帧 { $value3 } 中位数 { $median }ms p90 { $p90 }ms
log-gpu-hot-hot-ab-segment-starts-frame = 热-ab:第{ $value1 }段开始:第{ $value2 }段(第{ $value3 }段)
log-gpu-indirect-argument-clamp-no-compiler-took-it = 参数夹:没有编译器把它拿走
log-gpu-indirect-argument-clamps-made-early = 早期绘制的参数夹
log-gpu-indirect-no-argument-clamp-indirect-execution-dropped = 无参数夹: 已取消间接执行
log-gpu-indirect-no-batched-argument-clamp-records-are-clamped = 没有批量的参数夹: 记录一次被夹住
log-gpu-inplace-in-place-probe-line = 现场探测器:{ $line }
log-gpu-inplace-in-place-probe-took-0-ms = 现场探测器: 摄入{ $value1 }毫秒
log-gpu-inplace-no-view-of-the-title-s-pages = 游戏的页面除此之外没有查看
log-gpu-inplace-title-memory-in-place-windows-mb-title = 标题内存到位: { $value1 }窗口 { $value2 } MB, { $value3 } 标题缓冲器 { $value4 } MB(没有复制,没有刷新,没有复制回); 拒绝: { $value5 }视图内存或没有私人内存全部承诺, { $value6 }被主办方拒绝, { $value7 } 超过 VICTORY_INPLACE_MB ; { $value8 } 放弃,因为他们的内存改变
log-gpu-inplace-title-memory-not-opened-in-place-a = 标题内存未打开:取而代之的是副本
log-gpu-known-title-pipelines-known-from-earlier-runs = 已读取先前运行记录的游戏流水线
log-gpu-known-title-pipelines-not-written-down = 未记录的标题管线
log-gpu-known-title-pipelines-written-down = 已记录游戏流水线
log-gpu-land-blocks-landed-in-beside-the-guards-per = 每一帧的警卫旁边有路障:{ $value1 }, { $value2 }, 由他们经过的复制件所持有,不再占用(VICTORY_LAND_TAKEN = { $value3 })
log-gpu-land-landed-per-frame-0-pieces-0-with = 每帧回传 { $value1 } 个分块，{ $value2 } 个有新增字节。{ $value3 } 个 4 KiB 页面中，{ $value4 } 个有新增字节（{ $value5 } MB），有变化的 32 字节块共 { $value6 } MB，按双字写入 { $value7 } MB。经宿主视图回传 { $value8 } 块（VICTORY_LAND_BESIDE={ $value9 }），经游戏视图回传 { $value10 } 块，缺失 { $value11 } 页，同次回传中重复请求 { $value12 } MB。先前已回传 { $value13 } 块，共 { $value14 } MB（VICTORY_LAND_SKIP={ $value15 }）
log-gpu-land-landing-per-frame-victory-land-threads-which = 每帧回传（VICTORY_LAND={ $value1 }，{ $value2 } 个线程）：选取分块 { $value3 } ms，随后回传（见回传线程统计）。同时扫描系统内存副本 { $value4 } ms，之后再扫描 { $value5 } ms。合并回传数据 { $value6 } ms（各线程累计 { $value7 } ms，共 { $value8 } 项任务），合并其他数据 { $value9 } ms（各线程累计 { $value10 } ms）。各线程等待写入游戏字节 { $value11 } ms，处理内存保护 { $value12 } ms。之后清理范围 { $value13 } ms、处理读回和列表 { $value14 } ms、通知游戏 { $value15 } ms、其他 { $value16 } ms
log-gpu-lazy-copies-in-the-card-s-memory-this = 在卡片的内存中,只有最近写到的,在发件前的,和在扫码(VICTORY_LAZY_COMPARE_MB)中,才会比较如此大的拷贝.
log-gpu-lazy-flights-writes-to-big-card-copies-count = 飞机只写在最近写到的大卡片上(VICTORY_LAZY_NARROW)
log-gpu-lazy-lazy-compares-in-the-last-5-s = 懒惰在最后5 s (VICTORY_LAZY_COMPARE_MB ) 中比较 : 棋子与最近写的,在发送前,在扫描中比较 ; 被忽略; 发现已写;最近写
log-gpu-leave-pieces-left-on-the-card-per-frame = 每帧卡片上留下的片段(VICTORY_LAND_LEAVE):{ $value1 },{ $value2 } MB未获取或着陆
log-gpu-leave-victory-land-leave-list-not-read-nothing = VICTORY_LAND_LEAVE: 列表未读,卡片上无遗:{ $e }
log-gpu-leave-victory-land-leave-ranges-1-mb-of = VICTORY_LAND_LEAVE: { $value1 } 范围, { $value2 } MB 牌上留下的标题内存
log-gpu-lib-the-world-the-first-frame-of-500 = 世界:500幅或以上的第一幅画
log-gpu-library-a-copy-of-the-host-pipeline-library = 复制宿主管线库失败，将减少分片数
log-gpu-library-host-pipeline-library-loaded = 宿主流水线库已加载
log-gpu-library-host-pipeline-library-not-rebuilt-saved-whole = 无法重建宿主流水线库，已保存完整库
log-gpu-library-host-pipeline-library-not-rebuilt-this-run = 本次使用的流水线太少，保留现有宿主流水线库
log-gpu-library-host-pipeline-library-not-saved = 宿主流水线库保存失败
log-gpu-library-host-pipeline-library-not-saved-this-time = 本次未保存宿主流水线库，另一个进程正在保存
log-gpu-library-host-pipeline-library-not-serialised = 宿主流水线库序列化失败
log-gpu-library-host-pipeline-library-rebuilt-with-the-pipelines = 已用本次运行涉及的流水线重建宿主流水线库（VICTORY_LIBRARY_KEEP_MB=0 可关闭）
log-gpu-library-host-pipeline-library-rejected-starting-an-empty = 宿主流水线库加载失败，已新建空库
log-gpu-library-host-pipeline-library-saved = 宿主流水线库已保存
log-gpu-library-host-pipeline-library-shard-loads = 宿主流水线库分片加载情况
log-gpu-library-host-pipeline-library-shards-made-victory-library = 已创建宿主流水线库分片（VICTORY_LIBRARY_SHARDS）
log-gpu-library-no-host-pipeline-library-pipelines-are-not = 宿主流水线库不可用，无法保留流水线
log-gpu-library-no-host-pipeline-library-yet-starting-an = 未找到宿主流水线库，已新建空库
log-gpu-library-pipeline-library-slow-load = 管线库:慢载
log-gpu-library-the-host-pipeline-library-saved-last-could = 刚保存的宿主流水线库无法替换旧库
log-gpu-library-title-pipelines-to-start-early = 预先启动的游戏流水线
log-gpu-list-a-clear-of-a-buffer-s-unordered = 清除缓冲器的无序访问视图:未完成
log-gpu-list-a-clear-of-an-unordered-access-view = 清除此处未记录的无序访问视图:未完成
log-gpu-list-a-clear-the-host-never-did = 一个明确的主机从来没有这样做过
log-gpu-list-a-copy-between-two-title-textures-that = 在两个标题纹理之间保留一个共享主机纹理的复制件:第一个
log-gpu-list-a-list-is-cut-at-a-wait = 命令列表已在等待内存值的位置拆分
log-gpu-list-a-list-named-twice-by-a-submission = 等待内存值的提交文件两次命名的列表运行一次
log-gpu-list-a-list-s-put-pointer-or-limit = 列表的点数或限制不是零
log-gpu-list-a-list-waits-for-a-memory-value = 命令列表等待内存值
log-gpu-list-a-pipeline-sync = 管线同步
log-gpu-list-a-sample-mask-that-leaves-samples-out = 将样品抛出样品的样本掩码: 蒙面画丢弃这些像素
log-gpu-list-a-slow-texture-copy = 慢纹理副本
log-gpu-list-a-texture-to-buffer-copy-a-read = 纹理复制到缓冲区（读回）
log-gpu-list-clears-of-unordered-access-views-no-heap = 清除无序访问视图:没有堆其观点
log-gpu-list-command-list = 命令列表
log-gpu-list-console-command-list = 控制台命令列表
log-gpu-list-copy-between-a-stand-in-target-and = 在站点目标与标题格式的texels之间复制
log-gpu-list-copy-outside-its-buffer = 复制到缓冲器外
log-gpu-list-indirect-execution-dropped-first-time-for-this = 已跳过间接执行（首次遇到此签名）
log-gpu-list-indirect-mesh-dispatches-dropped = 间接网点发送下降
log-gpu-list-no-host-command-list = 没有主机命令列表
log-gpu-list-no-host-list-for-the-part-after = 等待后该部分没有主机列表: 等待移动到该部分的开始
log-gpu-list-rssetshadingrate-a-shading-rate-the-host-does = RSSetShadingRate:主机不适用的阴影率
log-gpu-list-setpixelshaderdepthforcezorderx-a-depth-order-the-host-does = SetPixelshader 深度ForceZ OrderX:主机不适用深度命令
log-gpu-loose-trace-container-pso-creation = 集装箱 PSO 创建
log-gpu-loose-trace-container-pso-first-bind = 集装箱 PSO先绑定
log-gpu-loose-trace-loose-pso-identity-trace-enabled-records-per = 启用松散的 PSO 身份追踪( 每种方法的记录)
log-gpu-loose-trace-loose-pso-rejected = 松动 PSO 被拒绝
log-gpu-loose-trace-loose-pso-trace-coverage = 分散的 PSO 跟踪覆盖
log-gpu-make-a-frame-held-past-victory-held-frame = 超过VICTORY_HELD_FRAME_MS:其提款机不会等待管线,直到下一个时间
log-gpu-make-a-pass-over-the-screen-dropped-after = 屏幕在等待时间被拉开后被丢弃的通道
log-gpu-make-a-pass-over-the-screen-ran-out = a 屏幕上的通过已耗尽等待时间: 后期帧绘制直到完成(VICTORY_SCREEN_WAIT_ONCE )
log-gpu-make-a-pass-over-the-screen-was-waited = a 屏幕上的通过等待(VICTORY_SCREEN_WAIT_MS = 0:每帧下降半秒)
log-gpu-make-compute-pipelines-this-frame-waited-its-most = 本帧等待计算流水线已达到时限，其余交由工作线程构建
log-gpu-make-draws-dropped-for-pipelines-not-made-yet = 流水线尚未就绪，相关绘制已跳过
log-gpu-make-host-pipeline-build-panicked = 宿主流水线构建异常
log-gpu-make-host-pipeline-not-made-the-pc-is = 可用内存不足，宿主流水线暂未构建。{ $RETRY_AFTER_MS } ms 后重试，期间跳过相关绘制
log-gpu-make-host-pipeline-wait-budget-per-frame = 每帧等待宿主流水线的时限
log-gpu-make-host-pipelines-all-made = 所有宿主流水线已构建
log-gpu-make-no-pipeline-library-saver = 没有管线库保存器
log-gpu-make-no-pipeline-worker = 无管线工人
log-gpu-make-opt-in-ray-tracing-compute-pass-skipping = 在关闭 BVH 构建器时启用了选入射线跟踪计算
log-gpu-make-pipeline-library-also-saved-on-a-timer = 管线库也保存在计时器上
log-gpu-make-pipeline-waits-stop-once-a-frame-is = 管线等待停止一旦一个框架 持有这么长的
log-gpu-make-pipeline-workers = 流水线工作线程
log-gpu-make-skinned-pipelines-waited-for-as-passes-over = 剥光的管线,等待在屏幕上经过(VICTORY_CHARACTER_WAIT )
log-gpu-make-the-early-list-s-pipelines-started-from = 已按记录提前构建清单上的流水线（VICTORY_PIPELINE_PREFETCH=0 可关闭）
log-gpu-make-workers-for-compute-pipelines-no-draw-asked = (VICTORY_COMPUTE_KEEP ) 计算管线工人
log-gpu-memguard-memory-guard-a-compile-is-put-off = 内存守护: 编译被推迟( 稍后再次制作; 进程继续进行)
log-gpu-memguard-memory-guard-a-driver-compile-starts-one = 内存保护：可用物理内存低于首个下限时改为串行驱动编译，编译后剩余可提交内存会低于第二个下限时推迟编译（VICTORY_MEMORY_FLOOR_MB、VICTORY_COMMIT_FLOOR_MB，0 可关闭相应检查）
log-gpu-memory-bvh-trace-text = bvh 追踪:{ $text }
log-gpu-memory-submissions-that-ask-for-structures-sizes-waited = 请求结构大小的提交文件,等待
log-gpu-memory-title-memory-by-address-a-shader-reads = 按地址访问游戏内存：着色器直接使用原始地址读写
log-gpu-memory-title-memory-by-address-no-more-pages = 按地址访问游戏内存：已达页面数量上限，其他页面读取返回 0
log-gpu-memory-title-memory-by-address-no-number-left = 按地址访问游戏内存：副本编号已用尽，后续副本的页面读取返回 0
log-gpu-memory-title-memory-by-address-no-other-arena = 按地址访问游戏内存：无法创建更多区域（{ $value1 }），本帧将不再重试
log-gpu-memory-title-memory-by-address-shaders-touched-pages = 按地址访问游戏内存：着色器访问的页面暂无副本，相关读取返回 0，写入被忽略。游戏所属页面的副本现已补齐
log-gpu-memory-title-memory-by-address-the-arenas-are = 按地址访问游戏内存：已写出内存区数据
log-gpu-memory-title-memory-by-address-the-structure-builder = 按地址访问游戏内存：加速结构构建器可以写入游戏缓冲区
log-gpu-memprobe-memory-probe-at-0-s-victory-mem = 在{ $value1 } s(VICTORY_MEM_PROBE):与卡片共用为{ $sr } GB /s,写作{ $sw } GB /s,{ $sf }断层;平面读作{ $pr } GB /s,写作{ $pw } GB /s,{ $pf }断层;过程取自上次探针以来的{ $value2 }页断层;在CPU XX { $cpu }上.
log-gpu-memprobe-victory-mem-probe-no-shared-buffer = VICTORY_MEM_PROBE :无共享缓冲器
log-gpu-menu-first-start-of-this-victory-exe-warmed = 此胜利的第一个开始. exe: 热身; 游戏再次开始
log-gpu-menu-first-start-the-warmed-mark-could-not = 第一个开始: 无法写入温暖的标记; 游戏继续进行,不重新开始
log-gpu-menu-settings-menu-not-saved = 设置菜单:未保存
log-gpu-menu-settings-menu-restart-failed = 设置菜单: 重新启动失败
log-gpu-menu-settings-menu-restarting = 设置菜单: 重新启动
log-gpu-menu-settings-menu-save-exported = 设置菜单: 保存导出
log-gpu-menu-settings-menu-save-import-not-staged = 设置菜单: 保存导入未完成
log-gpu-menu-settings-menu-save-import-staged-put-in = 设置菜单: 保存导入阶段;在下次启动时设置
log-gpu-menu-settings-menu-save-not-exported = 设置菜单: 保存不导出
log-gpu-menu-settings-menu-saved = 设置菜单:已保存
log-gpu-menu-settings-menu-saved-closing-game = 设置菜单：已保存，正在关闭游戏
log-gpu-merge-bases-of-merged-copies = 合并副本的基数
log-gpu-merge-indirect-executions-per-frame-all-0-joins = 每帧间接执行 { $all } 次，{ $joins } 次可与前一项合并（VICTORY_INDIRECT_MERGE=1，当前{ $value1 }），已合并 { $joined } 次。未合并原因：列表中的第一项 { $first }，中间有游戏记录调用 { $between }，使用计数缓冲区或涉及额外记录 { $counted }，要求独立执行 { $alone }，类型或流水线不同 { $differs }，专用步骤限制 { $clamped }，游戏更改绑定 { $rebound }，只更改根常量 { $constants }，绑定引起列表变化 { $unsettled }，记录位置不连续 { $apart }
log-gpu-mesh-rest-mesh-pipelines-are-unbound-before-other-work = 网状管线在其他工作之前不受限制(VICTORY_MESH_REST )
log-gpu-mesh-rest-mesh-pipelines-per-frame-victory-mesh-rest = 每帧网格着色流水线（VICTORY_MESH_REST={ $value1 }）：绑定 { $mesh } 次，执行其他工作前用空闲流水线替换 { $rests } 次（其中 { $draws } 次发生了绘制）
log-gpu-mesh-rest-no-rest-pipeline-mesh-pipelines-stay-bound = 没有休息管线:网状管线保持固定
log-gpu-mirror-a-mirror-s-view-is-given-the = 镜像的视图为周围的光线(VICTORY_MIRROR_AMBIENT )
log-gpu-mirror-no-light-for-mirrors-views = 镜像视图没有亮光
log-gpu-mirror-no-pipeline-to-light-a-mirror-s = 无法点亮镜像视图中此格式
log-gpu-object-method-not-implemented = 未执行的方法
log-gpu-object-named = 名称
log-gpu-object-unknown-interface = 未知的接口
log-gpu-pairmiss-pair-exchanges-that-ran-out-total-this = 双切换 : { $total }此帧,按程序散列: { $value1 }( 控制台程序在32行卡上的波段, 等待另一半运行时;他们的组离开程序时没有存储更多,所以输出没有为帧保存, 永远不会扭曲; 留在这条线上的程序有一半满足不同次数: VICTORY_WAVE_PAIR_NOT QQQhash> 使其远离形式)
log-gpu-picked-a-buffer-is-written-through-views-picked = 缓冲器通过从堆中选取的视图写成:{ $start } + { $len }(首次见于 + { $at };VICTORY_PICKED_WRITES = 1):随每一份呈件一起声明,可从这里写入
log-gpu-picked-a-shader-stores-through-views-it-picks = 通过它从堆中选择的视图(VICTORY_PICKED_WRITES=1)存储着色器
log-gpu-picked-views-picked-from-the-heap-per-frame = 从堆中选择的视图,每帧(VICTORY_PICKED_WRITES=1): { $declared } MB 为他们申报, { $looked } MB 依次查看; { $shown } 缓冲器在卡片上的无序视图,其中 { $found } 发现为书面
log-gpu-pipeline-deserializecomputepipelinestatex-a-part-is-missing = 取消计算 Pipeline StateX : 缺少一部分
log-gpu-pipeline-deserializecomputepipelinestatex-the-program-does-not-read = 取消程序计算 Pipeline StateX : 程序不读
log-gpu-pipeline-first-bind = 首次绑定流水线着色器
log-gpu-pipeline-getinformationx-the-console-shader-s-information-is = Get InformationX:这里不知道控制台遮蔽器的信息
log-gpu-pipeline-pipeline-state = 输油管状态
log-gpu-pipeline-pipeline-subobject-of-unknown-size-the-rest = 未知大小的管线子对象; 其余被忽略
log-gpu-pipeline-shader-does-not-translate-its-pipelines-draws = 无法转换着色器，已跳过相关流水线的绘制
log-gpu-pipeline-shader-translated = 着色器已转换
log-gpu-pipeline-the-ray-tracing-structure-builder-rests-for = 射线跟踪结构构建器为这个框架和下一个框架休息:它的阶段运行全部或无
log-gpu-pipeline-the-ray-tracing-structure-builder-runs-all = 射线跟踪结构的运行:其所有程序都有主管管线
log-gpu-pipeline-the-ray-tracing-structure-builder-stays-off = 射线跟踪结构的构建者停止运行:并非所有程序都有一个主机管线,其各个阶段都运行或没有运行
log-gpu-pipeline-truncated-pipeline-subobject-the-rest-is-ignored = 截断的管线子对象; 其余被忽略
log-gpu-pipeline-victory-skip-pipelines-expects-16-digit-shader = VICTORY_SKIP_PIPELINES 期望有 16 位的遮阳器散列
log-gpu-place-narrow-barriers-per-frame-victory-narrow-barriers = 每个框架的狭长障碍(VICTORY_NARROW_BARRIERS 掩码={ $mask }):将{ $value1 }缩小;第{ $value2 } 组跳过,第{ $value3 } 缩小,第{ $value4 }全球;第_buf { $value5 } 跳过,第{ $value6 } 缩小,第{ $value7 }全球;同步 { $value8 } 跳过,第{ $value9 }全球
log-gpu-play-contents-of-first-count-bytes = { $value1 }({ $value2 }):第一个{ $value3 } 计算 { $value4 } 字节 { $len }
log-gpu-play-copies-of-what-the-frame-changes = 框架更改的复制件
log-gpu-play-incomplete-replay-command-list = 不完整的重放命令列表
log-gpu-play-recreating-non-resident-allocations-as-resident = 将非驻留拨款重新设定为驻留
log-gpu-play-replay-gpu-page-fault = 重放GPU 页面错误
log-gpu-play-resource-not-made-e-r = { $value1 }未编制数据:{ $e }:{ $r }
log-gpu-play-root-signature-id-not-made-bytes-e = 根签名 { $id }未制作 ({ $value1 } 字节): { $e }
log-gpu-play-the-adapter-recorded-on-is-not-here = 记录在 ({ $value1 }) 上的适配器不在此列: 默认的适配器被使用
log-gpu-pool-a-block-of-buffers-is-not-resident = 一组缓冲器不为驻留居住
log-gpu-pool-a-block-of-texture-memory-is-not = 块纹理内存不为常住
log-gpu-pool-no-block-of-buffers = 无缓冲区块
log-gpu-pool-no-block-of-texture-memory = 无纹理内存块
log-gpu-pool-pool-a-texture-s-first-level-lies = 池:一个纹理的第一个关卡在它的开始之后
log-gpu-pool-pool-the-card-reads-a-pooled-texture = POOL:卡片读取了一个集合纹理的第一关 超过它被放进的片尾
log-gpu-pool-textures-cut-from-blocks-made-while-lists = 从仍在运行的列表运行时的块中切除的纹理:{ $n }
log-gpu-popwatch-pop-watch-frame-at-2-s-blips = 流行手表: { $value1 } at { $value2 } s: { $blips } blips, { $steps } 步骤, 单块 { $lone } ;在它面前的两帧中[使另一个纹理无效,保持,中性,stale] { $since }
log-gpu-popwatch-pop-watch-since-the-start-a-b = 公示表,自开工以来,A/B VICTORY_KEEP_SHOWN { $value1 } VICTORY_UPLOAD_AHEAD { $value2 }: { $value3 }框架,在其中的{ $value4 }(16x16的{ $value5 }区块), { $value6 }框架,其图片仍与{ $value7 }区块站在一起,在{ $value8 }区块中独居({ $value9 }区块)
log-gpu-port-cbv-renderer-port-5-victory-port-cbv-1 = 渲染器端口 5 (VICTORY_PORT_CBV = 1)每帧 : { $value1 } 表格的恒定缓冲器由卡片在位读取({ $value2 } KB没有复制,提交时没有步骤); 复制到以前: { $value3 }没有到位,{ $value4 }没有在16字节上; { $value5 } 标题位的恒定缓冲器有一个生双胞胎
log-gpu-port-renderer-port-1-a-stretch-of-the = 渲染器端口 1: 游戏的图形内存通过我们的视图作为主机堆打开 。
log-gpu-port-renderer-port-1-title-memory-in-place = 渲染器端口 1: 游戏内存到位,由游戏所在的卡读写
log-gpu-port-renderer-port-1-title-memory-not-in = 渲染器移植阶段 1：无法原位使用游戏内存，改用副本
log-gpu-port-renderer-port-1-victory-port-constants-1 = 渲染器移植阶段 1（VICTORY_PORT_CONSTANTS=1）：原位使用游戏的 { $value1 } 个图形内存区域（{ $value2 } MB），其中放置 { $value3 } 个游戏缓冲区和映射窗口，免除宿主复制、上传与回传。CPU 每帧从中读取 { $value4 } 次用于填充（{ $value5 } KB），另有 { $value6 } 次缓冲区复制涉及这些区域（{ $value7 } KB）。自启动以来拒绝：区域不连续 { $value8 }，未提交 { $value9 }，宿主拒绝 { $value10 }，无缓冲区 { $value11 }。{ $value12 } 个区域因重映射到其他页面而移除
log-gpu-query-query-heap = 查询堆
log-gpu-queue-a-black-frame-after-a-frame-that = 框后的黑色框,而非框
log-gpu-queue-a-page-mapping-failed = 页面映射失败
log-gpu-queue-a-present-runs-what-queues-held-since = 礼物会显示以前所排的队列(他们的等待没有得到满足)
log-gpu-queue-a-queue-is-told-to-wait-for = 命令队列等待栅栏
log-gpu-queue-a-queue-still-held-a-submission-at = 队列仍然保留着一份呈文:没有到达它的栅栏
log-gpu-queue-a-queue-waits-for-a-fence-not = 队列等待尚未到达的栅栏
log-gpu-queue-a-submission-is-given-to-its-queue = 提交内容按部分( 其列表等待内存值) 。
log-gpu-queue-a-submission-is-held-for-a-memory = 为内存值持有提交文件
log-gpu-queue-a-wait-for-a-memory-value-was = a 在当前未满足内存值的等待: 队列运行在
log-gpu-queue-black-frame-frame-d = 黑框 { $frame }: { $d }
log-gpu-queue-command-lists-submitted-no-host-gpu-runs = 提交命令列表;没有主机 GPU 运行它们
log-gpu-queue-command-queue = 命令队列
log-gpu-queue-console-command-queue = 控制台命令队列
log-gpu-queue-frame-presented-since-the-last-line-draws = 画面已呈现（自上次记录以来的绘制、调度次数，以及其中在宿主执行的次数）
log-gpu-queue-frames-with-dropped-draws-are-held-after = 装有空投图的帧在整幅画完后保持
log-gpu-queue-frames-with-dropped-draws-held = 带有空投图的帧
log-gpu-queue-frames-with-dropped-draws-held-to-the = 框中空投的图画被扣到极限;再次显示为
log-gpu-queue-levels-after-the-black-frame = 黑框后的关卡
log-gpu-queue-lists-of-a-submission-are-held-for = 为内存值保存提交文件列表
log-gpu-queue-pixel-programs-translated-so-far-whose-console = 迄今翻译的像素程序, 其控制台代码测试深度在它们之前:考虑到主机的早期测试( VICTORY_EARLY_DEPTH = 1) , 留下了后期测试( 切换) , 留下了它们写深度或天线
log-gpu-queue-shaders-from-the-cache-and-translated-so = 已从缓存载入及已转换的着色器统计
log-gpu-queue-slow-page-mapping-copy = 缓慢的页面映射副本
log-gpu-queue-the-title-makes-a-queue-all-run = 游戏会构成队列( 全部运行在我们一个直接队列上)
log-gpu-queue-the-title-resumes-a-queue = 游戏恢复队列
log-gpu-queue-the-title-s-present-passes-another-number = 游戏的当前通过另一个数的飞机(只显示第一架飞机的第一资源)
log-gpu-queue-the-title-s-queues-per-frame-victory = 游戏的队列( VICTORY_QUEUE_CENSUS = 1): { $value1 }
log-gpu-queue-the-title-suspends-a-queue = 游戏中止队列
log-gpu-reads-landed-mib-never-touched-by-other-code = 自启动以来,登陆的MiB从未受到过其他代码的触动(VICTORY_LAND_READS=1):观看的{ $all }页中的{ $left }页({ $value3 }%),最大(距离,再次着陆/观察):{ $value4 };大多数被触动的:{ $value5 }
log-gpu-record-a-hang-will-not-write-the-timeline = 挂起不会写入时间线
log-gpu-record-frame-recorder-not-started = 未启动帧记录器
log-gpu-record-frame-recorder-on = 打开帧记录器
log-gpu-record-frame-recorder-what = 帧记录器: { $what }
log-gpu-record-no-present-the-timeline-is-written-as = 无现成: 时间线按原样写
log-gpu-record-no-thread-to-write-the-timeline = 没有线程可以写入时间线
log-gpu-record-the-timeline-begins-victory-timeline = 时间表开始(VICTORY_TIMELINE )
log-gpu-record-the-timeline-is-without-samples-of-the = 时间线没有游戏线索的样本
log-gpu-recycle-a-list-s-buffers-taken-again-instead = (VICTORY_BUFFER_POOL = 1) 列表的缓冲器
log-gpu-refused-host-pipeline-failed-logged-once-per-key = 宿主流水线创建失败（每个键仅记录一次）
log-gpu-refused-host-pipeline-made-on-the-retry-without = 重试时绕过流水线库，宿主流水线已创建
log-gpu-refused-host-pipeline-refused-on-the-retry-too = 重试时宿主仍拒绝创建流水线
log-gpu-refused-host-shader-caps = 宿主着色器能力
log-gpu-refused-pipeline-failures-failed-host-pipelines-failed-untranslated = 输油管故障:{ $failed }主机输油管故障({ $value1 }),{ $untranslated }荫影不译.
log-gpu-report-the-timeline-could-not-be-written = 无法写入时长
log-gpu-report-the-timeline-is-written = 时间轴已写入
log-gpu-residency-host-memory-pressure-cleared = 清除主机内存压力
log-gpu-residency-host-memory-pressure-limiting-texture-prefetch-and = 主机内存压力: 限制纹理前置和闲置上传存储
log-gpu-residency-pagefiles-commit-can-grow-beyond-the-limit = 分页文件可扩展，系统提交上限可能提高（VICTORY_COMMIT_GROWTH=0 可关闭估算）
log-gpu-residency-small-shared-gpu-memory-budget-windows-and = 小型共享的GPU内存预算:窗口和发送到卡片内存(VICTORY_WINDOWS_BAR_MB=0,VICTORY_SEND_BAR=0选择退出).
log-gpu-resource-a-gpu-address-above-40-bits = a 地址在40位以上的GPU
log-gpu-resource-a-host-texture-is-not-resident = 主机纹理不是驻留
log-gpu-resource-a-placed-texture-lies-where-a-texture = a 放置的纹理位于主机所写的纹理,与它不同(宽度、高度、格式):{ $pair }, 级 { $value1 }和{ $value2 }, 层 { $value3 }和{ $value4 }
log-gpu-resource-a-title-texture-was-released-while-a = 标题纹理已发布,而列表尚未重设名称其主机副本
log-gpu-resource-a-view-in-another-format-than-its = 视图格式与宿主纹理的指定格式不同
log-gpu-resource-allocation-info = 分配信息
log-gpu-resource-committed-resource = 承诺资源
log-gpu-resource-depth-texture-with-unordered-access-lazy-twin = 支持无序访问的深度纹理（按需创建配对纹理）
log-gpu-resource-hard-flush-f7-also-staged-texture-staging = 硬冲压(F7):也是{ $staged }纹理中转缓冲器({ $value1 } MB) 放开并省去划掉的划痕块;工作回放:{ $emptied }
log-gpu-resource-heap = 堆
log-gpu-resource-host-format-casting = 宿主格式转换支持
log-gpu-resource-memory-for-the-title-from-our-allocator = 记忆来自我们分配器的游戏(一个堆或一个描述器堆)
log-gpu-resource-no-colour-twin-for-a-depth-texture = 深度纹理没有颜色双胞胎
log-gpu-resource-no-footprint-for-this-resource = 此资源没有脚印
log-gpu-resource-no-host-texture = 没有主机纹理
log-gpu-resource-no-size-for-this-resource = 此资源没有大小
log-gpu-resource-no-twin-for-a-depth-plane = 深度平面没有双胞胎
log-gpu-resource-page-pool = 页面池
log-gpu-resource-placed-resource-does-not-fit = 已放置资源不合适
log-gpu-resource-placed-texture-from-a-view = 从视图中放置纹理
log-gpu-resource-reclaimed-unmapped-idle-render-targets = 回收的未标记闲置目标
log-gpu-resource-resource-at-an-address = 地址上的资源
log-gpu-resource-room-for-textures-by-what-lies-free = 仅凭纹理块即可自由的纹理空间:卡片的内存在它的预算之内(VICTORY_ROOM_REAL,除非=0, 表示当时没有房间)
log-gpu-resource-texture-flush-host-copies-let-go-mb = 纹理冲洗({ $value1 }):{ $value2 }主机复制件放行,{ $value3 } MB:{ $went }单凭纹理持有({ $value4 } MB),{ $slot_went }用插槽显示({ $value5 } MB);卡片使用{ $value6 } MB在它面前的{ $value7 } MB预算.
log-gpu-resource-the-host-does-not-render-to-this = 宿主无法渲染到此格式，已使用替代格式
log-gpu-root-console-root-signature-flags-dropped = 调制台根签名旗已丢弃
log-gpu-root-no-host-d3d12-dll-to-deserialize-root = 没有主机 d3d12.dll 来解析根签名
log-gpu-root-no-host-d3d12-dll-to-serialize-root = 没有主机 d3d12.dll 来序列化根签名
log-gpu-root-no-host-d3dcompiler-47-dll-to-make = 没有主机 d3d 编译器_ 47.dll 来制作 blobs
log-gpu-root-root-signature = 根签名
log-gpu-sampled-could-not-map-sampled-marks-readback-buffer = 无法映射样本标记回溯缓冲
log-gpu-sampled-texture-slots-shaders-sample-are-marked-in = 着色器采样的纹理槽位在显存 DEFAULT 堆中标记（VICTORY_SAMPLED_MARKS=1）
log-gpu-samplers-a-root-signature-of-the-host-s = 未读取主机本身的根签名:它的静态采样器不在列表中
log-gpu-samplers-a-static-sampler-of-the-list-was = 清单的静态采样器被拒绝
log-gpu-samplers-static-samplers-made-in-the-order-of = 已按缓存列表的顺序创建静态采样器
log-gpu-samplers-the-list-of-static-samplers-could-not = 无法打开静态采样器列表; 它们的顺序是此进程本身的
log-gpu-samplers-the-list-of-static-samplers-was-not = 未写入静态采样器列表
log-gpu-save-share-save-import-could-not-be-applied = 无法应用导入
log-gpu-save-share-save-import-put-in-place-the-save = 保存导入: 已设置; 已替换的保存已先拉链
log-gpu-screenshot-screenshot-not-saved = 未保存的截图
log-gpu-screenshot-screenshot-not-saved-the-frame-is-not = 未保存的截图: 框架不是 8 或 10 位颜色
log-gpu-screenshot-screenshot-not-saved-the-read-back-buffer = 截图未保存:回读缓冲器未映射
log-gpu-screenshot-screenshot-saved = 截图已保存
log-gpu-send-the-pass-for-changed-words-is-made = 更改的字段为(VICTORY_SEND_PASS_AWAY)
log-gpu-shader-cache-lds-bounds-kept = 保留 LDS 界限
log-gpu-shader-cache-no-shader-cache = 没有阴影缓存
log-gpu-shader-cache-shader-cache-entry-carries-slot-sampled-while = 阴影缓存条目带有 SLOT_SAMPLED而 VICTORY_SAMPLED_MARKS = 0;再次翻译
log-gpu-shader-cache-shader-from-the-cache = 缓存的阴影
log-gpu-shader-cache-shader-translated-and-cached = 阴影翻译和缓存
log-gpu-shader-cache-shader-translated-cache-write-failed = 阴影翻译, 缓存写入失败
log-gpu-shader-cache-translations-at-once-on-the-pipeline-workers = 在管线工人中立即翻译
log-gpu-shader-cache-victory-early-depth-1-pixel-programs-whose = VICTORY_EARLY_DEPTH = 1: 其控制台代码测试深度在获得主机早期深度同步测试之前的像素程序
log-gpu-shader-cache-victory-shader-loop-limit-translated-loops-stop = VICTORY_SHADER_LOOP_LIMIT : 翻译循环更早停止
log-gpu-shadow-a-buffer-s-host-copy-is-in = 缓冲区的宿主副本已放入显存
log-gpu-shadow-a-host-copy-of-title-memory-is = 标题内存的主机拷贝在刷新后僵化, 连续三次: 内存被改变, 没有任何信息可说明( VICTORY_REFRESH_CHECK = 1)
log-gpu-shadow-a-write-combined-buffer-s-host-copy = 写入合并的缓冲器主机副本在 CPU 地图的卡片内存中
log-gpu-shadow-buffer-copied-to-the-host = 缓冲复制到主机
log-gpu-shadow-buffer-views-off-their-copy-s-elements = 其副本内容的缓冲视图(被拒绝并读为零;VICTORY_VIEW_BYTES=0再次拒绝):{ $value1 }要求每个帧,{ $value2 }新版+{ $value3 }回收版,{ $kept }保存({ $quarantined }隔离,{ $value4 } MiB集合)
log-gpu-shadow-card-buffer-limits = 显存缓冲区限制
log-gpu-shadow-card-room-for-windows = 显存映射窗口的可用空间
log-gpu-shadow-gpu-read-only-title-memory-noted-victory = GPU -注意到只读标题内存(VICTORY_GPU_RO_SKIP = { $value1 })
log-gpu-shadow-large-buffer-copied-to-the-host = 大缓冲区已复制到宿主
log-gpu-shadow-loose-memory-copied-to-the-host = 松散内存复制到主机
log-gpu-shadow-memory-a-copy-found-not-write-watched = 内存中发现的复制件没有被写入(每次刷新时都会复制完整) 。
log-gpu-shadow-no-card-copy-for-a-title-buffer = { $value1 } KiB没有卡片缓冲器:该卡有{ $value2 } MB使用{ $value3 } MB的预算,副本为{ $value4 } MB; 所制作的卡片最多持有{ $value5 } MB { $value6 } MB; { $n } 缓冲器至今已拒绝({ $value8 } MB),框架为{ $value9 }.
log-gpu-shadow-refreshes-of-copies-go-to-the-kept = 副本刷新到保存的线程中一次数条(VICTORY_WIDE_CHUNK )
log-gpu-shadow-shader-uav-write-clipped-gpu-read-only = 着色器 UAV 写入剪辑的 GPU - 仅读前缀/ 子范围( VICTORY_GPU_RO_SKIP = 0 禁用)
log-gpu-shadow-shader-writes-looked-for-on-the-cpu = 在CPU每帧中查找的阴影写法:{ $value1 } MB与{ $value2 }缓冲区外的窗口范围({ $value3 } MB快照),{ $value4 } MB在{ $value5 }产权缓冲范围副本({ $value6 } MB快照),其中{ $value7 } MB在1 MiB或更多副本(VICTORY_CARD_BUFFERS_MIN_MB = 1)中查找卡片。
log-gpu-shadow-the-thread-that-spreads-work-over-helpers = 向帮助者传播工作的线条会等待最后的线条(VICTORY_WAIT_SPIN)
log-gpu-shadow-threads-kept-for-refreshes-on-several-threads = 几个线程上为刷新而保留的线程(VICTORY_WIDE_THREADS )
log-gpu-shadow-victory-gpu-ro-check-gpu-write-merged = VICTORY_GPU_RO_CHECK: GPU 书写合并为 GPU - 仅读区域
log-gpu-shadow-walls-trace-shader-written-card-buffers-merged = 墙壁跟踪: 阴影写卡缓冲器在此帧中合并为标题内存
log-gpu-shadow-write-combined-title-memory-what-shaders-write = 游戏的写合并内存：着色器对副本的写入无需回传（VICTORY_WC_NO_BACK）
log-gpu-signature-command-signature = 命令签名
log-gpu-snap-frame-recorder-lists-are-recorded-from-now = 帧记录器:从现在开始记录列表
log-gpu-snap-frame-recorder-n = 帧记录器: { $n }
log-gpu-snap-frame-recorder-the-capture-failed-e = 帧记录器: 抓取失败: { $e }
log-gpu-snap-frame-recorder-the-frame-is-captured = 帧记录器: 帧被捕获
log-gpu-snap-frame-recorder-the-next-frame-is-captured = 帧记录器: 抓取下一个帧
log-gpu-spans-a-gpu-timestamp-of-the-title = a 游戏的GPU倍印章
log-gpu-spans-a-viewport-of-the-title = 游戏的视图
log-gpu-spans-gpu-timestamps-the-title-asked-for-per = GPU每帧要求的游戏印记: { $value1 }, 以 { $value2 } 组为单位, 一次写成
log-gpu-spans-no-stamps-around-submissions = 呈件周围没有邮票
log-gpu-spans-the-card-s-own-stamps-per-frame = 该卡片的每帧邮票: { $value1 } 提交件,在括号内工作 { $value2 }ms,在括号内工作 { $value3 }ms(包括未计量的助手和闲置的), 最长的 { $value4 }ms, { $value5 } 样本跳过
log-gpu-stamps-the-timeline-is-without-the-card-s = 时间线是没有卡的时间
log-gpu-streamline-dlss-frame-generation-colour-without-the-interface = DLSS 框架生成,没有接口的颜色,最后十行: { $copies } 复制品在游戏的界面复合材料前, { $tagged } 复制品以一个标记, { $missing } 复制品在框架生成材料上没有标记; { $composites } 接口复合材料将呈现的纹理( { $again } 复制品在列表中之后), { $others } 将其他管线绘制成一个
log-gpu-streamline-dlss-frame-generation-more-frames-asked-than = DLSS 框架生成: 所询问的帧数多于此卡生成数
log-gpu-streamline-dlss-frame-generation-needs-the-line-of = DLSS 框架生成需要提交文件的线条(VICTORY_THIN = 1 或 VICTORY_ASYNC_SUBMIT = 1): 框架生成不受影响
log-gpu-streamline-dlss-frame-generation-showed-one-frame-a = DLSS 框架生成显示一个框架的显示符, 更长的询问符( 状态 0): 关闭以再次询问
log-gpu-streamline-dlss-frame-generation-sldlssggetstate-after-the-present = DLSS 框架生成:当前之后的 slDLSSGGet State
log-gpu-streamline-dlss-frame-generation-status-changed-0-ok = DLSS 框架生成状态改变( 0 OK, 1 输出太小, 2 反射未见, 4 HDR格式, 8 常数无效, 16 后缓冲索引未请求)
log-gpu-streamline-dlss-frame-generation-stays-off-the-device = DLSS 框架生成不动:设备移交精简尚未完成
log-gpu-streamline-dlss-frame-generation-still-showed-one-frame = DLSS 框架生成器在被再次切换后仍然显示一个框架的礼物, 连续多次显示( 游戏的窗口没有焦点也会显示 ) :按原样保留,直到它再次显示更多
log-gpu-streamline-dlss-frame-generation-switched = DLSS 框架生成已切换
log-gpu-streamline-dlss-frame-generation-this-pipeline-draws-into = DLSS Frame 生成:此管线会吸收游戏的纹理( 场景的复合体确实存在;在此绘制的界面在界面复合体没有接口之前的颜色) 。
log-gpu-streamline-dlss-frame-generation-time-per-frame-the = DLSS框架生成,每帧时间:本调前显示线程{ $value1 }ms,其中{ $value2 }ms(最长的{ $value3 }ms),其后的{ $value4 }ms;在纬度标记中的{ $value5 }ms和要求帧生成状态的{ $value6 }ms中;一个增程记录在{ $value7 }ms中(它的{ $value8 }ms等待它与现在共享的锁);没有在{ $value9 }ms中记录的界面的颜色副本.
log-gpu-streamline-dlss-per-frame-2-upscalings-by-dlss = DLSS每帧:{ $value1 } 升幅由DLSS,{ $value2 }失败,{ $value3 } 留待游戏的FidelityFX({ $value4 } 至DLSS 至今) { $value5 }
log-gpu-streamline-dlss-streamline-recorded-an-upscaling-with-the = DLSS:简化记录了卡片内存在预算之后的升幅(警告:出VRAM,39):DLSS继续,帧率线则计算它们. Fram generation with crash frame, or a small DLSS mode, leave the card room.
log-gpu-streamline-dlss-the-driver-refused-nearly-every-upscaling = DLSS : 驱动程序拒绝几乎每次升级, 图片会留下黑色; DLSS 和帧生成为本次运行和游戏本身的 FSR 升级。如果 NVIDIA App 拥有 DLSS 游戏的 DLSS 覆盖功能( Graphics> 程序> DLSS Override), 则关闭它
log-gpu-streamline-dlss-the-title-s-upscaler-was-destroyed = DLSS: 游戏的提升器被毁; DLSS 放弃资源
log-gpu-streamline-dlss-the-upscaling-was-not-recorded-why = DLSS:没有记录升级:{ $why }(产出保持原有水平)
log-gpu-streamline-dlss-upscaling-recorded-in-place-of-the = DLSS : 升级记录取代游戏的FidelityFX
log-gpu-streamline-frame-generation-asked-from-the-settings-menu = 框架生成:从设置菜单中询问
log-gpu-streamline-fsr-3-frame-generation-stays-off-it = FSR 3 帧生成停止:它需要 DLSS 用于升级,它关闭,或者此卡片或这些文件不给;没有它, 游戏在开始时停止
log-gpu-streamline-fsr-4-recorded-upscale-inputs = FSR 4: 记录的提高规模投入
log-gpu-streamline-movie-plane-gate-notes-plane-uploads-noted = 电影平面门:注意到飞机上传的{ $notes }({ $bink } Bink标志),打开的{ $opened } Bink电影,关闭的{ $closed },仍然开放的{ $value1 };封存的{ $takes }礼物,没有封存的{ $misses }礼物
log-gpu-streamline-series-s-no-dlaa-its-1920x1080-scene = S系列:没有DLAA,其1920x1080场景在靴子屏幕期间停止游戏(0x8000003 at +0x2219650);场景停留在游戏自己的1280x720上.
log-gpu-streamline-streamline-could-not-proxy-fidelityfx-s-dxgi = 精简: 无法代理 FidelityFX 的 DXGI 工厂
log-gpu-streamline-streamline-loaded-manual-hooking-no-downloads = 简化装入( 手动挂钩,不下载)
log-gpu-streamline-streamline-name-has-no-version-code = 简化:{ $name }没有版本:{ $value1 }({ $code })
log-gpu-streamline-streamline-name-is-not-supported-here-why = 简化:此处不支持{ $name }:{ $why }
log-gpu-streamline-streamline-name-is-supported-on-this-gpu = 简化:在本GPU上支持{ $name }
log-gpu-streamline-streamline-name-loaded = 简化: { $name } 已装入
log-gpu-streamline-streamline-no-code = 简化:无{ $value1 }({ $value2 },{ $code })
log-gpu-streamline-streamline-no-native-queue-behind-the-proxy = 精简: 代理服务器后面没有本地队列: { $value1 } ({ $code } )
log-gpu-streamline-streamline-no-queue-from-the-device-proxy = 精简: 设备代理服务器没有队列
log-gpu-streamline-streamline-our-swap-chain-is-streamline-s-2 = 精简:我们的互换链是Sequine的代名词(VICTORY_STREAMLINE_PRESENT = 1):它看到每一个现值
log-gpu-streamline-streamline-reflex-low-latency-needed-by-frame = 简化:折射低空(按帧生成需要,仅在运行时)
log-gpu-streamline-streamline-slsetd3ddevice-failed-code-dlss-and-frame = 简化: slSetD3DDevice 失败: { $value1 }( { $code } ); DLSS 和帧生成停止
log-gpu-streamline-streamline-the-device-was-not-upgraded-code = 精简:设备没有升级:{ $value1 }({ $code } )
log-gpu-streamline-streamline-the-direct-queue-was-made-through = 精简: 直接队列是通过设备代理( 框架生成) 实现的
log-gpu-streamline-streamline-the-dxgi-factory-was-not-upgraded = 简化:DXGI工厂没有升级:{ $value1 }({ $code })
log-gpu-streamline-streamline-the-swap-chain-could-not-be = 精简: 无法通过代理服务器进行互换链; 和以前一样进行, 关闭帧生成
log-gpu-streamline-streamline-the-swap-chain-was-not-upgraded = 精简:互换链没有升级:{ $value1 }({ $code });演示文稿不为精简所覆盖
log-gpu-streamline-streamline-why-dlss-and-frame-generation-stay = 精简:{ $why };DLSS和帧生成停止,游戏本身的升级和我们目前的运行
log-gpu-streamline-version-frame-generation-on-presents-with-it = { $version } 帧生成: { $on } 与它一起显示( { $hudless } 带有没有接口的颜色), { $off } 关闭, { $failed } 准备发送失败
log-gpu-streamline-what-did-not-load = { $what }:未装入
log-gpu-streamline-what-loaded = { $what }: 已装入
log-gpu-tdr-gpu-timeout-detection-tdrlevel-tdrdelay-tdrddidelay = GPU 超时检测（TdrLevel、TdrDelay、TdrDdiDelay）
log-gpu-texback-a-read-back-buffer-could-not-be = 无法映射回读缓冲
log-gpu-texback-a-texture-copied-back-could-not-be = 无法将复制回来的纹理打砖
log-gpu-texback-skipping-texture-readbacks-whose-title-allocation-changed = 跳过标题分配更改的纹理回读
log-gpu-texback-texture-readback-landed = 纹理读回已完成
log-gpu-texback-texture-readback-landed-victory-texback-same-1 = 纹理读回已完成
log-gpu-texback-textures-of-these-kinds-that-shaders-write = 这些类型的纹理经着色器写入后会复制回游戏内存（VICTORY_TEXTURE_BACK）
log-gpu-texture-a-sampled-texture-s-memory-is-all = 样本纹理的内存为零( 尚未流出, 或已读取失败的 BCPack)
log-gpu-texture-a-view-over-a-texture-the-host = 查看一个纹理上的视图 复制到的主机会从中切换其级别
log-gpu-texture-a-view-placed-in-the-memory-of = 宿主写入的纹理带有不同格式的视图，读取时由宿主复制该纹理
log-gpu-texture-hero-lead-a-placed-texture-view-lies = HERO LEAD: 放置的纹理视图位于复制到主机的纹理内存:它从标题内存中填充, 副本从未到达
log-gpu-texture-linear-planes-the-cpu-writes-uploads-left = 线性平面 CPU 写道: 上传由于内存没有改变而被忽略(VICTORY_PLANE_SAME = 0: 全部完成)
log-gpu-texture-no-buffer-of-zeros = 无零缓冲
log-gpu-texture-prelude-upload-left-out-the-host-wrote = 前奏上传被忽略:主机在记录样本的列表后写下纹理
log-gpu-texture-texture-contents-uploaded-from-title-memory = 从标题内存上传的纹理内容
log-gpu-texture-texture-not-detiled = 纹理未磨损
log-gpu-texture-upload-over-host-write-a-list-holds = UPROAD OV HOST WRITE:一个列表持有标题内存的纹理上传,在另一列表写到主机GPU后提交.
log-gpu-thin-a-thread-less-to-translate-lists = 要翻译列表的线索减少
log-gpu-thin-list-calls-are-written-down-and-translated = 命令列表调用由独立线程记录并转换（VICTORY_THIN=1）
log-gpu-thin-list-calls-translated-by-threads-of-ours = 每帧由独立线程转换命令列表（VICTORY_THIN）：转换调用 { $value1 } 次，所有线程共耗时 { $value2 } ms，涉及 { $value3 } 个列表和 { $value4 } 个片段。中途转交 { $value5 } 次。烘焙绘制在调用处转换 { $value6 } 次（自上次统计以来共 { $value7 } 次），游戏每帧提前等待 { $value8 } ms（VICTORY_THIN_BAKE={ $value9 }）。省略重复状态调用 { $value10 } 次
log-gpu-thin-translated-lists-word-for-word-as-one = 翻译的字数在前为一至三帧(VICTORY_THIN_REPEAT):列出{ $value2 }的{ $value1 }(翻译的{ $value3 }ms),同称{ $value4 }; 调用{ $value6 }的{ $value5 }, 间接调用{ $value8 }的{ $value7 }, 抽取{ $value10 }的{ $value9 }; 调用{ $value11 }({ $value12 })前面的调用。
log-gpu-tiles-host-copies-of-title-textures-take-the = 标题纹理的主机副本按级别取卡片的内存级别
log-gpu-tiles-no-heap-for-texture-levels-given-on = 需要时给出的纹理水平没有堆 :这些水平保持空位
log-gpu-tiles-textures-with-levels-on-demand-alive-made = 符合要求的纹理: { $value1 }活性(至今已制作{ $value2 }), { $value3 } MB 给予{ $value4 }级的卡片, { $value5 } MB没有分配到所有权等级的卡片没有保留(如果每个等级都有内存的话, { $value6 } MB); 游泳池的堆 { $value7 } MB(到目前为止还给卡片);由于前面的行: { $calls }在{ $micros }微秒中调用更新图; 在所有{ $value11 }呼叫中, { $value12 }微秒中; { $value13 } 上传离开一个没有内存的级别(卡上无房间,或无螺旋), { $value14 } 上传被再次记录到一个级别(截至目前为止); { $value8 } 上传入
log-gpu-titlewrite-a-write-of-the-title-s-that = 游戏的写法 大多改变什么,注意到
log-gpu-traffic-bytes-of-host-copies-over-the-bus = 每帧总线上主机副本的字节:{ $value1 } MB上方({ $value2 }没有从中获取任何副本),{ $value3 } MB上方({ $value4 }无副本发送到),{ $value5 }上方;最多:
log-gpu-traffic-landings-in-title-memory-looked-at-by = 游戏内存中以刷新器查看的着陆(VICTORY_LAND_ECHO = 0: 发送): { $value1 } MB 已经持有并离开, { $value2 } MB 游戏也是
log-gpu-traffic-start-x-len-x-2-mb-up = { $start } + { $len }: { $value1 } MB 以 { $value2 } 不同块排列, { $value3 } MB 以 { $value4 } , { $both } 两种方式获得.
log-gpu-two-queues-submissions-are-planned-for-a-compute-queue = 计划为直接排队(VICTORY_ASYNC_QUEUE = 计划)旁边的计算队列提交文件;一切运行如前
log-gpu-two-queues-victory-async-queue-1-the-title-s = VICTORY_ASYNC_QUEUE = 1: 游戏在主机计算队列上的计算工作没有构建(其列表记录为直接列表); 仅规划,如 VICTORY_ASYNC_QUEUE = 计划, 并且所有运行在直接队列上
log-gpu-upcheck-up-copy-check-a-copy-out-of = 复制检查,复制件出处:{ $n }乘{ $len }字节从{ $src }到{ $dst }:{ $what }(在那里为{ $declared }字节)
log-gpu-upcheck-up-copy-check-at-rest-copies-mb = 其余:{ $value1 }份、{ $value2 }份、MB份、{ $words }份、{ $value3 }份、与CPU份不同
log-gpu-upcheck-up-copy-check-at-rest-start-x = 其余部分: { $start } + { $len } : { $words }字组中的{ $pieces }不是CPU侧: { $value1 }
log-gpu-upcheck-up-copy-check-copies-out-of-place = 上卷检查,副本出处:{ $n }({ $bytes }字节):{ $what }
log-gpu-upcheck-up-copy-check-n-refreshes-of-r = 更新检查:{ $n } { $r } + { $rn } 读作标题内存,即空中飞行可通过{ $w } + { $wn }(最近一次在{ $a }. { $b } )写入标题内存.
log-gpu-upcheck-up-copy-check-older-values-sent-up = 上卷检查:旧值发送到{ $start } + { $len }:{ $value1 }字,以{ $value2 }块表示:{ $value3 }
log-gpu-upcheck-up-copy-check-pieces-kb-sent-up = 上卷检查:{ $value1 }({ $value2 } KB)再次以{ $value3 }缓冲器发送;其中{ $value4 }在卡片所写的{ $value5 }字数上加了一个旧值
log-gpu-upcheck-up-copy-check-the-look-at-rest = 复制检查: 无法查看剩余部分
log-gpu-upcheck-up-copy-check-the-look-at-rest-2 = 上卷检查: 检查了剩余部分
log-gpu-upload-address-space-for-memory-shaders-read-by = 用地址读取的内存阴影的地址空间,在开始时保留
log-gpu-upload-an-upload-from-the-process-heap-instead = 从进程堆上传: 射线追踪可能错过其中的一部分
log-gpu-upload-low-memory-reserved-early-victory-low-early = 早期保留低内存( VICTORY_LOW_EARLY_MB )
log-gpu-upload-memory-for-lists-uploads-where-shaders-reach = 命令列表的上传内存，由着色器按地址访问
log-gpu-upload-no-room-left-below-2-37-for = 2^37以下没有空余空间可供用地址读取内存着色器; 无人再次寻找第二秒
log-gpu-upq-upload-copy-queue-unavailable-using-original-uploads = 无法上传副本队列; 使用原始上传
log-gpu-upq-upload-queue-gpu-wait-failed-waiting-on = 上传队列 GPU 等待失败; 等待 CPU
log-gpu-upq-upload-queue-preparation-failed-using-original-uploads = 上传队列准备失败; 使用原始上传
log-gpu-upq-victory-upload-queue-1-independent-buffer-copy = VICTORY_UPLOAD_QUEUE = 1: 已准备好独立的缓冲副本队列
log-gpu-upq-victory-upload-queue-at-mib-sent-1 = VICTORY_UPLOAD_QUEUE at { $value1 } MiB: { $sent } 上传/帧, { $value2 } MB /帧, { $fallback } 倒置/帧
log-gpu-upq-victory-upload-queue-sent-1-uploads-frame = VICTORY_UPLOAD_QUEUE: { $sent } 上传/帧,{ $value1 } MB /帧,{ $fallback } 倒置/帧
log-gpu-upscale-fallback-fallback-upscaling-bilinear-where-dlss-took-none = 后退提升( 双线) ,其中 DLSS没有取出, 游戏本身不能运行
log-gpu-upscale-fallback-fallback-upscaling-the-pass-was-not-made = 后退升级:没有通过
log-gpu-watch-a-placeholder-of-the-title-s-was = 游戏的占位符上没有人告诉(VICTORY_KNOWN_HOLES = 0 问)
log-gpu-watch-accesses-of-title-threads-that-waited-for = 等待地图变化的标题线条的访问权限
log-gpu-watch-the-host-does-not-tell-placeholders-memoryregioninformationex = 主机不告诉占位符( MemoryRegion InformationEx):运行时间自己的保留被取而代之
log-gpu-watch-title-memory-not-written = 标题内存未写入
