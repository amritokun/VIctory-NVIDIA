//! Simplified Chinese text for the settings overlay. The option IDs and saved values stay language-independent.

pub(super) fn text(english: &str) -> &str {
    match english {
        "WHAT LIMITS FPS (F2)" => "帧率瓶颈分析 (F2)",
        "FRAME GENERATION" => "帧生成",
        "FRAME GEN TYPE" => "帧生成技术",
        "FRAME GEN PAUSED IN MOVIES" => "过场动画暂停帧生成",
        "MFG UNLOCKER (MOD, RTX 20/30)" => "MFG 解锁补丁 (RTX 20/30)",
        "FORCE 3X ON RTX 40 (MOD)" => "RTX 40 强制 3X (补丁)",
        "FRAME RATE CAP" => "帧率上限",
        "FPS AT THE TOP" => "顶部帧率显示",
        "STATS PANEL (F3)" => "性能面板 (F3)",
        "FULLSCREEN (NO BORDER)" => "无边框全屏",
        "CONTROLS" => "操作方式",
        "MOUSE CAPTURE" => "锁定鼠标指针",
        "MOUSE AND KEYBOARD" => "鼠标和键盘",
        "KEY BINDINGS" => "按键绑定",
        "VEHICLE AUTO-CENTER" => "驾驶镜头自动回正",
        "ENGLISH KEYBOARD" => "英文键盘布局",
        "GPU" => "显卡",
        "CONSOLE" => "主机模式",
        "SERIES X PICTURE" => "Series X 分辨率",
        "SERIES S PICTURE" => "Series S 渲染分辨率",
        "DLSS MODEL" => "DLSS 模型",
        "LIGHT ESTIMATE" => "近似照明",
        "GRAY SHADOW LIFT" => "暗部提亮",
        "NEUTRAL PROBE LIGHT" => "中性探针补光",
        "REFLECTION ESTIMATE" => "近似反射",
        "FOG CAP" => "雾效亮度上限",
        "RAY TRACING" => "光线追踪",
        "WATER LIGHT" => "水体照明",
        "FACE RELOCATION AND HEAT HAZE" => "面部重定位与热浪",
        "EARLY DEPTH TEST" => "提前深度测试",
        "SKIP BIG COPY-BACKS" => "跳过大型缓冲区回读",
        "SOFT VIEWS (NO CUT FREEZES)" => "软件内存映射",
        "TEXTURE NO WAIT" => "纹理异步显示",
        "REPAINTED TEXTURES" => "重绘纹理检查",
        "RELAY (SPEED, TRIANGLES)" => "渲染转发",
        "CARD STEPS" => "显卡执行阶段",
        "CONSTANTS AFTER PLACED COPIES" => "复制后读取常量",
        "NARROW GPU BARRIERS" => "缩小 GPU 同步范围",
        "INDIRECT BATCH" => "间接绘制批处理",
        "CARD COMPARES FROM (KB)" => "显卡比较阈值 (KB)",
        "CONSTANTS HEAP IN PLACE" => "常量堆驻留显存",
        "THIN LISTS" => "精简命令列表",
        "JOIN PARTS" => "合并任务块",
        "ASYNC SUBMIT (FRAME GEN WITHOUT THIN)" => "异步提交",
        "ENGLISH" => "英文",
        "CHINESE (SIMPLIFIED)" => "简体中文",
        "MENU LANGUAGE" => "菜单语言",
        "OFF" => "关闭",
        "ON" => "开启",
        "AUTO" => "自动",
        "QUALITY" => "质量",
        "BALANCED" => "均衡",
        "PERFORMANCE" => "性能",
        "ULTRA PERFORMANCE" => "超级性能",
        "DLAA (NATIVE)" => "DLAA (原生)",
        "6X (MOST)" => "6X (最大)",
        "FSR 3 (OLDER CARDS)" => "FSR 3 (旧显卡)",
        "FSR 4 (EXPERIMENTAL)" => "FSR 4 (实验)",
        "NONE" => "无",
        "30 (THE GAME)" => "30 (主机默认)",
        "KEYBOARD" => "键鼠",
        "GAMEPAD" => "手柄",
        "DUALSENSE (NATIVE)" => "DualSense (原生)",
        "ENTER OPENS" => "回车打开",
        "SERIES S (FASTER)" => "Series S (更快)",
        "1080P TO 1440P" => "1080P 升至 1440P",
        "1280X720 (THE GAME)" => "1280X720 (主机默认)",
        "640X360 (FASTEST)" => "640X360 (最快)",
        "DEFAULT" => "默认",
        "AUTO (BY MODE)" => "自动 (按模式)",
        "0% (OFF)" => "0% (关闭)",
        "100% (MAX)" => "100% (最大)",
        "LEFT OUT" => "跳过",
        "RUN (SLOWER, SMEARS)" => "执行 (可能拖影)",
        "EVERY FRAME" => "每帧",
        "EVERY 4 FRAMES" => "每 4 帧",
        "0 OFF" => "0 (关闭)",
        "1 (OFF)" => "1 (关闭)",
        "NOT SET" => "未设置",
        "SAVE AND RESTART NOW" => "保存并立即重启",
        "SAVE FOR NEXT START" => "保存供下次启动",
        "PRELOAD SHADERS (RESTARTS THE GAME)" => "预编译着色器 (重启游戏)",
        "CLEAR SHADER CACHE (RESTARTS THE GAME)" => "清除着色器缓存 (重启游戏)",
        "RESET ALL TO PLAY DEFAULTS" => "恢复启动默认设置",
        "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)" => "导出存档到 SAVES",
        "IMPORT SAVE (PICK FROM SAVES)" => "从 SAVES 导入存档",
        "CLOSE" => "关闭菜单",
        "SETTINGS       F1/ESC OR L3+R3 OR B/CIRCLE CLOSES" => "设置   F1/ESC 或 L3+R3 或 B/圆圈关闭",
        "SETTINGS       F1/ESC OR B/CIRCLE CLOSES" => "设置   F1/ESC 或 B/圆圈关闭",
        "SETTINGS                       F1 OR ESC CLOSES" => "设置   F1 或 ESC 关闭",
        "D-PAD/ARROWS PICK OR CHANGE   A/CROSS OR ENTER SELECTS" => "方向键选择或调整   A/叉键或回车确认",
        "UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER DOES IT" => "上下选择   左右调整   回车确认",
        "* = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE" => "* 表示已更改，非即时选项下次启动生效",
        " LIVE" => " 即时",
        " *LIVE" => " *即时",
        "IMPORT SAVE                       ESC GOES BACK" => "导入存档   ESC 返回",
        "IMPORT SAVE                 ESC OR B/CIRCLE GOES BACK" => "导入存档   ESC 或 B/圆圈返回",
        "UP/DOWN PICK  ENTER TWICE IMPORTS IT" => "上下选择   连按两次回车导入",
        "UP/DOWN PICK   ENTER OR A/CROSS TWICE TO IMPORT" => "上下选择   回车或 A/叉键按两次导入",
        "  NONE YET: PUT A SAVE ZIP INTO SAVES IN THE GAME FOLDER" => "  暂无存档，请将 ZIP 放入游戏目录的 SAVES",
        "BACK TO THE SETTINGS" => "返回设置",
        "KEY BINDINGS                      ESC GOES BACK" => "按键绑定   ESC 返回",
        "UP/DOWN PICK  ENTER, THEN A KEY OR MOUSE BUTTON" => "上下选择   回车后按键盘键或鼠标键",
        "TURN ON MOUSE AND KEYBOARD AND RESTART FIRST" => "请先开启鼠标和键盘，再重启游戏",
        "ENTER AGAIN: IMPORT IT AND RESTART THE GAME" => "再按回车导入并重启游戏",
        "ENTER AGAIN: SAVE, CLOSE THE GAME AND PRELOAD" => "再按回车保存、退出并开始预编译",
        "ENTER AGAIN: SAVE, CLOSE THE GAME AND CLEAR SHADERS" => "再按回车保存、退出并清除着色器缓存",
        "NO FOLDER FOR THE SETTINGS FILE" => "找不到设置文件所在目录",
        "SAVED. APPLIES AT THE NEXT START" => "已保存，下次启动生效",
        "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME" => "已保存，由 VICTORY.EXE 启动时生效",
        "COULD NOT SAVE THE SETTINGS FILE" => "保存设置文件失败",
        "SAVED. START THE LAUNCHER AGAIN YOURSELF" => "已保存，请手动重新启动启动器",
        "SAVED, BUT THE RESTART FAILED" => "已保存，重启失败",
        "WARMED UP, BUT THE MARK WOULD NOT WRITE: THIS RUN GOES ON" => "已预热，写入标记失败，本次继续运行",
        "SAVE FOLDERS NOT KNOWN IN THIS START" => "本次启动无法定位存档目录",
        "NOTHING TO EXPORT: THE GAME HAS NOT SAVED YET" => "游戏还未存档，无法导出",
        "EXPORT FAILED: THE GAME FOLDER CANNOT BE WRITTEN" => "导出失败，无法写入游戏目录",
        "NO SAVE TO IMPORT: PUT ONE IN SAVES FIRST" => "请先把存档放入 SAVES 目录",
        "IMPORT FAILED: NO SAVE IN THAT ZIP" => "导入失败，ZIP 内没有存档",
        "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE" => "导入失败，ZIP 损坏或不是存档",
        "IMPORTED, BUT THE RESTART FAILED: CLOSE THE GAME NOW" => "已导入，重启失败，请关闭游戏",
        "RESET. PLAY DEFAULTS AT THE NEXT START" => "已重置，下次启动恢复默认",
        "SAVED. ON NOW" => "已保存，立即生效",
        "COULD NOT SAVE BINDINGS.INI" => "保存 BINDINGS.INI 失败",
        "PRESS A KEY OR MOUSE BUTTON: " => "请按键盘键或鼠标键: ",
        "EXPORTED TO SAVES: " => "已导出到 SAVES: ",
        " IN SAVES" => " 个存档",
        "MOVE FORWARD" => "向前移动",
        "MOVE BACK" => "向后移动",
        "MOVE LEFT" => "向左移动",
        "MOVE RIGHT" => "向右移动",
        "RT (SHOOT, ACCELERATE)" => "RT (射击、加速)",
        "LT (AIM, BRAKE)" => "LT (瞄准、刹车)",
        "A (CONFIRM)" => "A (确认)",
        "B (BACK)" => "B (返回)",
        "Y (CAR IN OR OUT)" => "Y (上下车)",
        "LEFT STICK CLICK" => "按下左摇杆",
        "RIGHT STICK CLICK" => "按下右摇杆",
        "MENU" => "菜单键",
        "VIEW" => "视图键",
        "D-PAD UP" => "方向键上",
        "D-PAD DOWN" => "方向键下",
        "D-PAD LEFT" => "方向键左",
        "D-PAD RIGHT" => "方向键右",
        "MOUSE SENSITIVITY" => "鼠标灵敏度",
        "MOUSE SENSITIVITY: " => "鼠标灵敏度: ",
        _ => english,
    }
}

/// The descriptions are matched as three-line blocks so the Chinese lines can wrap independently.
pub(super) fn about(english: [&'static str; 3]) -> [&'static str; 3] {
    match english[0] {
        "MAKES EVERY SHADER AHEAD, THEN STARTS THE GAME AGAIN." => [
            "提前翻译着色器并构建用过的管线。",
            "完成后会重启游戏，耗时取决于硬件。",
            "更新版本后可能需要重新预编译。",
        ],
        "DELETES THE SHADERS AND PIPELINES MADE SO FAR AND RESTARTS." => [
            "删除已生成的着色器和管线并重启。",
            "清理后首次启动可能缺少部分画面。",
            "可再启动一次或预编译，存档会保留。",
        ],
        "MAKES A ZIP OF YOUR SAVE IN SAVES, IN THE FOLDER OF" => [
            "将存档打包到游戏目录的 SAVES。",
            "将 ZIP 分享给其他玩家即可。",
            "原存档保留，导出包不包含设置。",
        ],
        "PUT A SAVE ZIP INTO SAVES, IN THE FOLDER OF" => [
            "把存档 ZIP 放进游戏目录的 SAVES。",
            "在此按回车打开列表，再选择存档。",
            "导入时保留现有游戏设置。",
        ],
        "THE SAVE ZIPS IN SAVES, IN THE GAME FOLDER, NEWEST FIRST." => [
            "显示 SAVES 中的存档，最新的在前。",
            "按两次回车导入所选存档并重启。",
            "导入前会把原存档备份到 SAVES。",
        ],
        "RTX 40: 3X DLSS FRAME GEN THROUGH MFG UNLOCKER (A MOD)." => [
            "RTX 40 通过 MFG 补丁开启 3X 帧生成。",
            "RTX 40 缺少呈现节奏控制，3X 可能比 2X 抖。",
            "显卡不支持时保持 2X，下次启动生效。",
        ],
        "A MOD, NOT OURS: DLSS FRAME GEN ON RTX 20 AND 30 CARDS." => [
            "第三方补丁，为 RTX 20/30 开启 DLSS 帧生成。",
            "开启后会从补丁项目的 GITHUB 下载并加载。",
            "NVIDIA 未正式支持，启动失败时可关闭。",
        ],
        "NVIDIA DLSS FILES MISSING (ABOUT 70 MB FROM NVIDIA)." => [
            "缺少 NVIDIA DLSS 文件，下载约 70 MB。",
            "用 VICTORY 启动时，保存并重启即可下载。",
            "脚本启动请运行 GET-NVIDIA-DLSS.CMD。",
        ],
        "RESTART REQUIRED TO ENABLE FRAME GENERATION: THIS RUN" => [
            "本次启动时未启用帧生成，开启需重启。",
            "选择保存并立即重启即可开启。",
            "启用后可即时调整倍数或关闭。",
        ],
        "THE SIZE THE GAME RENDERS AT. THE PICTURE IS 1920X1080." => [
            "游戏内部渲染分辨率，输出为 1920X1080。",
            "720 质量、626 均衡、540 性能、360 超级性能。",
            "720 以下需开启 DLSS，DLAA 会导致启动失败。",
        ],
        "BRIGHTENS DARK SCENE PIXELS BEFORE THE INTERFACE." => [
            "在叠加界面前提亮画面暗部。",
            "0% 为关闭，100% 为最大提亮幅度。",
            "即时生效，保存后无需重启。",
        ],
        "SAVES THESE SETTINGS AND STARTS THE GAME AGAIN WITH THEM." => [
            "保存设置，并用新设置重启游戏。",
            "上次存档后的进度会丢失。",
            "",
        ],
        "SAVES THESE SETTINGS FOR THE NEXT START. EACH CHANGE IS" => [
            "保存当前设置，供下次启动使用。",
            "每次调整也会自动保存。",
            "",
        ],
        "DELETES YOUR SAVED SETTINGS: THE LAUNCHER DEFAULTS COME" => [
            "清除已保存的设置，下次启动恢复默认。",
            "游戏存档会保留。",
            "",
        ],
        "CLOSES THIS MENU. CHANGES ARE SAVED AS YOU MAKE THEM." => [
            "关闭设置菜单，修改时已自动保存。",
            "",
            "",
        ],
        "THE KEY OR MOUSE BUTTON PRESSED REPLACES THE LINE KEYS." => [
            "用按下的键盘键或鼠标键替换所选绑定。",
            "ESC 取消，方向键左右可调节鼠标灵敏度。",
            "写入 BINDINGS.INI 后即时生效。",
        ],
        "A LINE AT THE TOP SAYS WHAT HOLDS THE FRAME RATE BACK" => [
            "屏幕顶部显示当前帧率瓶颈和建议。",
            "包括显卡、CPU 和尚未编译完成的着色器。",
            "游玩时按 F2 切换。",
        ],
        "NVIDIA DLSS: THE GAME DRAWS A SMALLER PICTURE AND DLSS" => [
            "降低内部渲染分辨率，再用 NVIDIA DLSS 放大。",
            "质量档画面更清晰，性能档优先帧率。",
            "需要 RTX 显卡，关闭时使用游戏原有画面。",
        ],
        "ADDS FRAMES MADE BETWEEN THE GAME FRAMES: SMOOTHER" => [
            "在游戏渲染的帧之间生成额外的帧。",
            "画面更顺滑，输入延迟可能略增。2X 显示双倍帧。",
            "3X 及以上需要 RTX 50 或第三方补丁。",
        ],
        "WHICH FRAME GENERATION: DLSS ON RTX 40 AND LATER, OR" => [
            "选择帧生成技术，RTX 40 及以上可用 DLSS。",
            "较旧显卡可用 AMD FSR 3，仅支持 2X。",
            "自动模式会选择显卡支持的技术。",
        ],
        "ON: FRAME GENERATION PAUSES WHILE THE GAME PLAYS A MOVIE." => [
            "开启时，处理过场动画会暂停帧生成。",
            "游戏在游玩中也经常处理视频。",
            "开启后可能导致帧生成始终暂停。",
        ],
        "THE MOST FRAMES A SECOND SHOWN. 30 IS WHAT THE GAME RUNS" => [
            "限制每秒显示帧数，主机默认 30 FPS。",
            "限制帧率有助于稳定出帧和降低温度。",
            "无表示按电脑能达到的帧率运行。",
        ],
        "THE LINE AT THE TOP OF THE SCREEN WITH THE FRAME RATE" => [
            "在屏幕顶部显示帧率和帧耗时。",
            "",
            "",
        ],
        "A PANEL OF NUMBERS: FRAME TIMES, CARD AND MEMORY USE," => [
            "显示帧耗时、显卡和内存用量等信息。",
            "也显示哪些工作被跳过或仍在等待。",
            "游玩时按 F3 切换。",
        ],
        "ON: THE GAME FILLS THE SCREEN IN A WINDOW WITH NO BORDER." => [
            "开启后用无边框窗口填满屏幕。",
            "关闭后可移动窗口或调整大小。",
            "",
        ],
        "AUTO: CONTROLLER PROMPTS, KEYBOARD ONES WHEN MOUSE AND" => [
            "自动模式随键鼠开关调整按键提示。",
            "手柄和 DUALSENSE 模式只向游戏提供手柄。",
            "键鼠模式始终让游戏识别键盘和鼠标。",
        ],
        "ON: THE MOUSE STAYS IN THE GAME WINDOW AND ITS POINTER" => [
            "开启后指针被锁在游戏窗口内并隐藏。",
            "关闭后指针可自由移出窗口。",
            "",
        ],
        "ON: PLAY WITH A KEYBOARD AND MOUSE (THE KEYS ARE IN KEY" => [
            "开启后可用键盘和鼠标游玩。",
            "可在按键绑定里修改按键，显示键盘提示。",
            "关闭时使用手柄和手柄提示。",
        ],
        "ENTER OPENS THE LIST OF ACTIONS AND THEIR KEYS, TO PUT" => [
            "按回车打开动作列表，可重新绑定键鼠。",
            "需要先开启鼠标和键盘。",
            "",
        ],
        "ON: THE GAME SWINGS THE CAMERA BACK BEHIND A VEHICLE" => [
            "开启后，驾驶镜头会自动回到车后。",
            "关闭后，镜头保持在手动转到的方向。",
            "",
        ],
        "ON: AN ENGLISH KEYBOARD LAYOUT IS USED IN THE GAME" => [
            "在游戏窗口中使用英文键盘布局。",
            "可减少输入法拦截游戏按键的情况。",
            "",
        ],
        "WHICH GRAPHICS CARD RUNS THE GAME, ON A PC WITH MORE" => [
            "有多块显卡时，选择运行游戏的显卡。",
            "自动模式由 WINDOWS 和游戏选择。",
            "",
        ],
        "WHICH CONSOLE THE GAME RUNS AS. SERIES X: MORE DETAIL AT" => [
            "选择游戏运行时所识别的主机模式。",
            "SERIES X 画面细节更多，分辨率更高。",
            "SERIES S 画面负担较低，适合性能较弱的显卡。",
        ],
        "THE SIZE THE GAME DRAWS AT AS A SERIES X. SMALLER IS" => [
            "SERIES X 模式下的画面分辨率。",
            "1080P 升至 1440P 会以 1080P 渲染并放大。",
            "降低分辨率可减轻渲染负担。",
        ],
        "THE DLSS MODEL THAT UPSCALES. DEFAULT: THE ONE THE GAME" => [
            "选择用于超分辨率的 DLSS 模型。",
            "默认采用游戏原有模型。",
            "自动采用 NVIDIA 建议的模型，也可手选。",
        ],
        "LIGHT FOR PLACES THE GAME LIGHTS WITH ITS RAY TRACING," => [
            "光追关闭时，为原本由光追照亮的区域补光。",
            "数值越高，阴影越亮。",
            "关闭后，室内和阴影会更暗。",
        ],
        "ON: PLAIN GRAY LIGHT WHERE THE LIGHT ESTIMATE HAS NONE," => [
            "为近似照明未覆盖的地方提供中性灰补光。",
            "用于减轻异常色偏。",
            "开启光追或关闭近似照明时无效。",
        ],
        "ON: REFLECTIONS GET A STAND-IN FOR WHAT THEY WOULD SHOW," => [
            "用近似结果填充反射，替代默认的天空反射。",
            "可能出现异常颜色，反射不正常时可关闭。",
            "",
        ],
        "THE MOST LIGHT THE FOG AND HAZE MAY HAVE. LOWER KEEPS" => [
            "限制雾和霾的亮度，降低可避免雾层过亮。",
            "无表示保留游戏原有亮度。",
            "",
        ],
        "THE RAY TRACING OF THE GAME: LIGHT, SHADOWS, REFLECTIONS." => [
            "开启游戏的光追照明、阴影和反射。",
            "画质较好，同时增加渲染负担和显存占用。",
            "关闭后改用近似照明。",
        ],
        "ON: THE WATER GETS THE LIGHT OF ITS OWN DEPTH. OFF: THE" => [
            "开启时水体光照随深度变化。",
            "关闭后水面更暗、更蓝，渲染通常略快。",
            "",
        ],
        "LEFT OUT: TWO STEPS OF THE GAME ARE SKIPPED, THE FACE" => [
            "可跳过面部重定位和热浪两个步骤。",
            "跳过可提速，并减少部分显卡的显示问题。",
            "选择执行会恢复这两个步骤。",
        ],
        "ON: PIXELS HIDDEN BEHIND OTHERS ARE DROPPED BEFORE THEY" => [
            "提前丢弃被遮挡的像素，节省着色开销。",
            "主机也使用这一优化，关闭选项用于测试。",
            "",
        ],
        "ON: WHAT SHADERS WRITE INTO BIG BUFFERS STAYS ON THE" => [
            "着色器写入的大缓冲区可留在显卡上。",
            "省去每帧传回系统内存的开销。",
            "如果画面缺少部分内容，可关闭测试。",
        ],
        "ON: MEMORY THE GAME MAPS TWICE IS KEPT AS COPIES, NOT" => [
            "用复制实现游戏的重复内存映射。",
            "可规避 WINDOWS 映射在镜头切换时卡住的问题。",
            "",
        ],
        "ON: A TEXTURE STILL LOADING IS SHOWN WITH WHAT IS THERE," => [
            "使用已载入部分绘制纹理，避免等待全部载入。",
            "可以减少卡顿，纹理可能会短暂模糊。",
            "",
        ],
        "TEXTURES THE GAME PAINTS AGAIN WITHOUT SAYING SO ARE" => [
            "设置重绘纹理的检查频率。",
            "频率越高，越早看到更新，也更消耗性能。",
            "关闭后使用常规检查。",
        ],
        "SENDS THE DRAWING OF THE GAME TO THE CARD FROM A THREAD" => [
            "由兼容层线程向显卡转发绘制命令。",
            "较高档位可能提速。",
            "出现异常三角形时可降低档位。",
        ],
        "STEPS THAT WAITED FOR THE CARD ON THE CPU ARE DONE ON THE" => [
            "把原本由 CPU 等待显卡的步骤交给显卡执行。",
            "高档位通常更快，画面异常时可降低档位。",
            "",
        ],
        "ON: A FILL THAT READS WHAT A COPY JUST WROTE TAKES IT" => [
            "复制后直接从显卡读取填充常量。",
            "省去等待步骤，部分电脑可因此提速。",
            "",
        ],
        "ON: THE WAITS BETWEEN GPU WORK COVER ONLY WHAT IS USED," => [
            "GPU 同步仅覆盖使用中的资源。",
            "可能提速，画面异常时可关闭测试。",
            "",
        ],
        "DRAWS THE GAME HAS THE CARD WORK OUT ARE SENT IN BATCHES." => [
            "批量提交显卡生成的间接绘制命令。",
            "档位越高，批次可包含越多命令。",
            "画面缺少内容时可降低档位。",
        ],
        "THE SMALLEST GAME BUFFER CHECKED FOR CHANGES ON THE CARD" => [
            "达到阈值的游戏缓冲区由显卡检查变化。",
            "64 KB 会交给显卡更多比较工作。",
            "可减轻 CPU 负担，同时增加显存用量。",
        ],
        "ON: THE SMALL GRAPHICS HEAP OF THE GAME LIVES IN CARD" => [
            "将小型图形常量堆直接放在显存中。",
            "属于实验选项，画面异常时可关闭。",
            "",
        ],
        "ON: THE DRAWING CALLS OF THE GAME ARE RECORDED ON OUR" => [
            "通过兼容层线程记录绘制命令，通常更快。",
            "帧生成需要精简命令列表或异步提交。",
            "",
        ],
        "HOW MANY PARTS OF THE GAME WORK ARE SENT TO THE CARD AS" => [
            "将多个游戏任务块合并后送往显卡。",
            "设为 8 时，提交次数更少，CPU 开销更低。",
            "",
        ],
        "ON: WORK FOR THE CARD IS SENT FROM A THREAD OF OURS, IN" => [
            "由兼容层线程按顺序向显卡提交任务。",
            "关闭精简命令列表时，开启此项可支持帧生成。",
            "",
        ],
        "CHANGES THE LANGUAGE OF THE F1 MENU IMMEDIATELY." => [
            "切换 F1 菜单语言，即时生效。",
            "",
            "",
        ],
        _ => english,
    }
}

/// Keep ASCII columns narrow so mixed setting values and button names line up.
pub(super) fn columns(c: char) -> u32 {
    if c.is_ascii() { 1 } else { 2 }
}

/// Draw into a private top-down DIB. Only the text mask goes to the D3D back buffer,
/// so the menu keeps the existing colours in SDR and HDR and needs no bundled font.
pub(super) fn rasterize(lines: &[String], width: u32, height: u32, scale: u32) -> Option<Vec<u8>> {
    use super::{CELL, COLUMNS, LINES, RIM};
    use windows::Win32::Foundation::COLORREF;
    use windows::Win32::Graphics::Gdi::*;
    use windows::core::{PCWSTR, w};

    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width as i32,
            biHeight: -(height as i32),
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = std::ptr::null_mut();
    // SAFETY: the DIB owns width * height writable u32 pixels while bitmap lives.
    // The private DC and font are used on this thread and released before returning.
    unsafe {
        let bitmap = CreateDIBSection(None, &info, DIB_RGB_COLORS, &mut pixels, None, 0).ok()?;
        let dc = CreateCompatibleDC(None);
        let font = CreateFontW(
            -(((CELL.1 - 1) * scale) as i32), 0, 0, 0, FW_MEDIUM.0 as i32, 0, 0, 0,
            DEFAULT_CHARSET, OUT_DEFAULT_PRECIS, CLIP_DEFAULT_PRECIS, NONANTIALIASED_QUALITY,
            DEFAULT_PITCH.0 as u32, w!("Microsoft YaHei UI"),
        );
        let result = if dc.is_invalid() || font.is_invalid() || pixels.is_null() {
            None
        } else {
            let previous_bitmap = SelectObject(dc, HGDIOBJ(bitmap.0));
            let previous_font = SelectObject(dc, HGDIOBJ(font.0));
            let output = if previous_bitmap.is_invalid() || previous_font.is_invalid() {
                None
            } else {
                let count = width as usize * height as usize;
                std::ptr::write_bytes(pixels.cast::<u32>(), 0, count);
                let _ = SetBkMode(dc, TRANSPARENT);
                let _ = SetTextColor(dc, COLORREF(0x00ff_ffff));
                for (row, line) in lines.iter().take(LINES as usize).enumerate() {
                    let mut text = Vec::new();
                    let mut advances = Vec::new();
                    for c in super::fit(line, COLUMNS).chars() {
                        let mut encoded = [0; 2];
                        let encoded = c.encode_utf16(&mut encoded);
                        text.extend_from_slice(encoded);
                        advances.resize(advances.len() + encoded.len() - 1, 0);
                        advances.push((columns(c) * CELL.0 * scale) as i32);
                    }
                    if !text.is_empty() {
                        let _ = ExtTextOutW(
                            dc, (RIM * scale) as i32, ((RIM + row as u32 * CELL.1) * scale) as i32,
                            ETO_OPTIONS(0), None, PCWSTR(text.as_ptr()), text.len() as u32,
                            Some(advances.as_ptr()),
                        );
                    }
                }
                let _ = GdiFlush();
                let bitmap_pixels = std::slice::from_raw_parts(pixels.cast::<u32>(), count);
                Some(bitmap_pixels.iter().map(|pixel| u8::from(pixel & 0x00ff_ffff != 0)).collect())
            };
            if !previous_font.is_invalid() {
                let _ = SelectObject(dc, previous_font);
            }
            if !previous_bitmap.is_invalid() {
                let _ = SelectObject(dc, previous_bitmap);
            }
            output
        };
        if !dc.is_invalid() {
            let _ = DeleteDC(dc);
        }
        if !font.is_invalid() {
            let _ = DeleteObject(HGDIOBJ(font.0));
        }
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        result
    }
}
