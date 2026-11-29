//! Translations and Windows font rasterisation for the F1 overlay.

use std::path::PathBuf;

use windows::Win32::Graphics::Dxgi::Common::{
    DXGI_FORMAT, DXGI_FORMAT_R10G10B10A2_UNORM, DXGI_FORMAT_R16G16B16A16_FLOAT,
};
use windows_sys::Win32::Graphics::Gdi::*;

use super::{CELL, RIM, size};

pub(super) const VAR: &str = "VICTORY_UI_LANGUAGE";

pub(super) fn initial(path: Option<PathBuf>) -> String {
    let saved = (|| {
        let saved = std::fs::read_to_string(path?).ok()?;
        saved.lines().rev().filter_map(|line| line.split_once('='))
            .find(|(key, _)| key.trim() == VAR)
            .map(|(_, value)| value.trim().to_owned())
    })();
    let value = saved.or_else(|| std::env::var(VAR).ok());
    if value.as_deref() == Some("zh-CN") { "zh-CN".to_owned() } else { String::new() }
}

pub(super) fn translate(line: &str) -> Option<String> {
    if let Some(label) = line.strip_prefix("> ").or_else(|| line.strip_prefix("  ")) {
        let translated = text(label);
        if translated != label {
            return Some(format!("{}{}", &line[..2], translated));
        }
    }
    if let Some(label) = line.strip_prefix("PRESS A KEY OR MOUSE BUTTON: ") {
        return Some(format!("请按键盘或鼠标按键：{}", text(label)));
    }
    if let Some(value) = line.strip_prefix("MOUSE SENSITIVITY: ") {
        return Some(format!("鼠标灵敏度：{value}"));
    }
    if let Some((label, value)) = line.split_once(": ")
        && text(label) != label
    {
        return Some(format!("{}：{value}", text(label)));
    }
    if let Some(count) = line.strip_suffix(" IN SAVES") {
        return Some(format!("Saves 中有 {count} 个存档"));
    }
    let translated = text(line);
    (translated != line).then(|| translated.to_owned())
}

pub(super) fn text(english: &str) -> &str {
    match english {
        "LANGUAGE" => "语言 / LANGUAGE",
        "ENGLISH" => "英语",
        "SIMPLIFIED CHINESE" => "简体中文",
        "SETTINGS       F1/ESC OR L3+R3 OR B/CIRCLE CLOSES" => "设置  F1/ESC、L3+R3 或 B/○ 关闭",
        "SETTINGS       F1/ESC OR B/CIRCLE CLOSES" => "设置  F1/ESC 或 B/○ 关闭",
        "SETTINGS                       F1 OR ESC CLOSES" => "设置  F1 或 ESC 关闭",
        "D-PAD/ARROWS PICK OR CHANGE   A/CROSS OR ENTER SELECTS" => "方向键选择或切换  A/× 或 Enter 确认",
        "UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER DOES IT" => "上下选择  左右切换  Enter 确认",
        "WHAT LIMITS FPS (F2)" => "帧率瓶颈提示 (F2)",
        "FRAME GENERATION" => "帧生成",
        "FRAME GEN TYPE" => "帧生成类型",
        "FRAME GEN PAUSED IN MOVIES" => "过场影片暂停帧生成",
        "MFG UNLOCKER (MOD, RTX 20/30)" => "MFG 解锁模组 (RTX 20/30)",
        "FORCE 3X ON RTX 40 (MOD)" => "RTX 40 强制 3 倍帧生成（模组）",
        "FRAME RATE CAP" => "帧率上限",
        "FPS AT THE TOP" => "顶部帧率显示",
        "STATS PANEL (F3)" => "统计面板 (F3)",
        "FULLSCREEN (NO BORDER)" => "无边框全屏",
        "CONTROLS" => "输入设备",
        "MOUSE CAPTURE" => "捕获鼠标",
        "MOUSE AND KEYBOARD" => "键鼠输入",
        "KEY BINDINGS" => "按键绑定",
        "VEHICLE AUTO-CENTER" => "载具视角自动回正",
        "ENGLISH KEYBOARD" => "英文键盘",
        "GPU" => "显卡",
        "CONSOLE" => "主机模式",
        "SERIES X PICTURE" => "Series X 分辨率",
        "SERIES S PICTURE" => "Series S 分辨率",
        "DLSS MODEL" => "DLSS 模型",
        "LIGHT ESTIMATE" => "光照估算",
        "GRAY SHADOW LIFT" => "灰暗阴影提亮",
        "NEUTRAL PROBE LIGHT" => "中性探针光照",
        "REFLECTION ESTIMATE" => "反射估算",
        "FOG CAP" => "雾效上限",
        "RAY TRACING" => "光线追踪",
        "WATER LIGHT" => "水面光照",
        "FACE RELOCATION AND HEAT HAZE" => "面部重定位和热浪",
        "EARLY DEPTH TEST" => "提前深度测试",
        "SKIP BIG COPY-BACKS" => "跳过大型回复制",
        "SOFT VIEWS (NO CUT FREEZES)" => "软视图（减少转场卡顿）",
        "TEXTURE NO WAIT" => "纹理加载免等待",
        "REPAINTED TEXTURES" => "纹理重绘",
        "RELAY (SPEED, TRIANGLES)" => "中继（三角形处理加速）",
        "CARD STEPS" => "显卡处理阶段",
        "CONSTANTS AFTER PLACED COPIES" => "放置资源复制后处理常量",
        "NARROW GPU BARRIERS" => "缩小 GPU 屏障范围",
        "INDIRECT BATCH" => "间接命令批处理",
        "CARD COMPARES FROM (KB)" => "显卡比较起始大小 (KB)",
        "CONSTANTS HEAP IN PLACE" => "常量堆原位更新",
        "THIN LISTS" => "精简命令列表",
        "JOIN PARTS" => "合并分段",
        "ASYNC SUBMIT (FRAME GEN WITHOUT THIN)" => "异步提交（帧生成，无需精简列表）",
        "ON" => "开",
        "OFF" => "关",
        "AUTO" => "自动",
        "NONE" => "无",
        "DEFAULT" => "默认",
        "NOT SET" => "未设置",
        "QUALITY" => "质量",
        "BALANCED" => "平衡",
        "PERFORMANCE" => "性能",
        "ULTRA PERFORMANCE" => "超高性能",
        "DLAA (NATIVE)" => "DLAA（原生）",
        "FSR 3 (OLDER CARDS)" => "FSR 3（旧显卡）",
        "FSR 4 (EXPERIMENTAL)" => "FSR 4（实验性）",
        "6X (MOST)" => "6 倍（最高）",
        "30 (THE GAME)" => "30（游戏默认）",
        "KEYBOARD" => "键盘",
        "GAMEPAD" => "手柄",
        "DUALSENSE (NATIVE)" => "DualSense（原生）",
        "ENTER OPENS" => "Enter 打开",
        "SERIES S (FASTER)" => "Series S（更快）",
        "1080P TO 1440P" => "1080p 至 1440p",
        "1280X720 (THE GAME)" => "1280×720（游戏默认）",
        "640X360 (FASTEST)" => "640×360（最快）",
        "AUTO (BY MODE)" => "按模式自动选择",
        "0% (OFF)" => "0%（关）",
        "100% (MAX)" => "100%（最大）",
        "LEFT OUT" => "跳过",
        "RUN (SLOWER, SMEARS)" => "启用（较慢，可能拖影）",
        "EVERY FRAME" => "每帧",
        "EVERY 4 FRAMES" => "每 4 帧",
        "1 (OFF)" => "1（关）",
        "0 OFF" => "0（关）",
        " LIVE" => " 即时",
        " *LIVE" => " *即时",
        "SAVE AND RESTART NOW" => "保存并立即重启",
        "SAVE FOR NEXT START" => "保存供下次启动",
        "PRELOAD SHADERS (RESTARTS THE GAME)" => "预加载着色器（重启游戏）",
        "CLEAR SHADER CACHE (RESTARTS THE GAME)" => "清除着色器缓存（重启游戏）",
        "RESET ALL TO PLAY DEFAULTS" => "恢复启动器默认设置",
        "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)" => "导出存档到游戏目录下的 Saves",
        "IMPORT SAVE (PICK FROM SAVES)" => "从 Saves 导入存档",
        "CLOSE" => "关闭",
        "BACK TO THE SETTINGS" => "返回设置",
        "IMPORT SAVE                       ESC GOES BACK" => "导入存档  ESC 返回",
        "UP/DOWN PICK  ENTER TWICE IMPORTS IT" => "上下选择  按两次 Enter 导入",
        "IMPORT SAVE                 ESC OR B/CIRCLE GOES BACK" => "导入存档  ESC 或 B/○ 返回",
        "UP/DOWN PICK   ENTER OR A/CROSS TWICE TO IMPORT" => "上下选择  按两次 Enter 或 A/× 导入",
        "  NONE YET: PUT A SAVE ZIP INTO SAVES IN THE GAME FOLDER" => "暂无存档，请将存档 ZIP 放入游戏目录下的 Saves",
        "KEY BINDINGS                      ESC GOES BACK" => "按键绑定  ESC 返回",
        "UP/DOWN PICK  ENTER, THEN A KEY OR MOUSE BUTTON" => "上下选择  按 Enter 后按键盘或鼠标按键",
        "* = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE" => "* 表示已修改，标有“即时”的选项立即生效，其余下次启动生效",
        "SAVED. ON NOW" => "已保存，立即生效",
        "SAVED. APPLIES AT THE NEXT START" => "已保存，下次启动生效",
        "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME" => "已保存，通过 victory.exe 启动游戏时生效",
        "NO FOLDER FOR THE SETTINGS FILE" => "找不到设置文件的目录",
        "COULD NOT SAVE THE SETTINGS FILE" => "无法保存设置文件",
        "RESET. PLAY DEFAULTS AT THE NEXT START" => "已重置，下次启动使用默认设置",
        "ENTER AGAIN: SAVE, CLOSE THE GAME AND PRELOAD" => "再按 Enter 保存、关闭游戏并预加载着色器",
        "ENTER AGAIN: SAVE, CLOSE THE GAME AND CLEAR SHADERS" => "再按 Enter 保存、关闭游戏并清除着色器缓存",
        "ENTER AGAIN: IMPORT IT AND RESTART THE GAME" => "再按 Enter 导入选定存档并重启游戏",
        "RESTART REQUIRED TO ENABLE FRAME GENERATION" => "需要重启才能启用帧生成",
        "COULD NOT SAVE BINDINGS.INI" => "无法保存 bindings.ini",
        "TURN ON MOUSE AND KEYBOARD AND RESTART FIRST" => "请先启用键鼠输入并重启",
        "MOVE FORWARD" => "向前移动",
        "MOVE BACK" => "向后移动",
        "MOVE LEFT" => "向左移动",
        "MOVE RIGHT" => "向右移动",
        "RT (SHOOT, ACCELERATE)" => "RT（射击、加速）",
        "LT (AIM, BRAKE)" => "LT（瞄准、刹车）",
        "A (CONFIRM)" => "A（确认）",
        "B (BACK)" => "B（返回）",
        "Y (CAR IN OR OUT)" => "Y（上下车）",
        "LEFT STICK CLICK" => "按下左摇杆",
        "RIGHT STICK CLICK" => "按下右摇杆",
        "MENU" => "菜单键",
        "VIEW" => "视图键",
        "D-PAD UP" => "方向键上",
        "D-PAD DOWN" => "方向键下",
        "D-PAD LEFT" => "方向键左",
        "D-PAD RIGHT" => "方向键右",
        "MOUSE SENSITIVITY" => "鼠标灵敏度",
        "SAVED. START THE LAUNCHER AGAIN YOURSELF" => "已保存，请手动重启启动器",
        "SAVED, BUT THE RESTART FAILED" => "已保存，重启失败",
        "WARMED UP, BUT THE MARK WOULD NOT WRITE: THIS RUN GOES ON" => "预热已完成，无法写入标记，本次运行继续",
        "SAVE FOLDERS NOT KNOWN IN THIS START" => "本次启动未找到存档目录",
        "EXPORTED TO SAVES" => "已导出到 Saves",
        "NOTHING TO EXPORT: THE GAME HAS NOT SAVED YET" => "游戏尚未保存进度，没有可导出的存档",
        "EXPORT FAILED: THE GAME FOLDER CANNOT BE WRITTEN" => "导出失败，无法写入游戏目录",
        "NO SAVE TO IMPORT: PUT ONE IN SAVES FIRST" => "没有可导入的存档，请先将存档放入 Saves",
        "IMPORT FAILED: NO SAVE IN THAT ZIP" => "导入失败，ZIP 中没有存档",
        "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE" => "导入失败，ZIP 已损坏或内容不是存档",
        "IMPORTED, BUT THE RESTART FAILED: CLOSE THE GAME NOW" => "存档已导入，重启失败，请关闭游戏",
        "CHANGES THE F1 MENU LANGUAGE IMMEDIATELY." => "立即切换 F1 菜单语言。",
        "MAKES EVERY SHADER AHEAD, THEN STARTS THE GAME AGAIN." => "提前编译所有着色器，然后重启游戏。",
        "TAKES A WHILE: MAYBE A LONG TIME, DEPENDING ON HARDWARE." => "耗时取决于硬件，可能需要较长时间。",
        "A LATER UPDATE OF THIS BUILD MAY NEED A NEW PRELOAD." => "更新程序后可能需要重新预加载。",
        "DELETES THE SHADERS AND PIPELINES MADE SO FAR AND RESTARTS." => "删除已生成的着色器和管线，然后重启游戏。",
        "THE FIRST START AFTER IT MAY MISS PARTS OF THE PICTURE:" => "清除后首次启动可能缺少部分画面。",
        "START ONCE MORE, OR PRELOAD SHADERS. SAVES ARE KEPT." => "再启动一次或预加载着色器即可，存档会保留。",
        "MAKES A ZIP OF YOUR SAVE IN SAVES, IN THE FOLDER OF" => "将存档打包为 ZIP，放入游戏目录下的 Saves。",
        "GAME_SCARLETT_MASTER.EXE. SEND THAT ZIP TO SHARE IT." => "可将该 ZIP 发给其他玩家。",
        "YOUR SAVE STAYS AS IT IS. GAME SETTINGS ARE LEFT OUT." => "原存档会保留，ZIP 中不包含游戏设置。",
        "PUT A SAVE ZIP INTO SAVES, IN THE FOLDER OF" => "将存档 ZIP 放入游戏目录下的 Saves。",
        "GAME_SCARLETT_MASTER.EXE, THEN PRESS ENTER HERE AND" => "在此按 Enter 打开列表。",
        "PICK IT FROM THE LIST. YOUR GAME SETTINGS ARE KEPT." => "从列表中选择存档，游戏设置会保留。",
        "THE SAVE ZIPS IN SAVES, IN THE GAME FOLDER, NEWEST FIRST." => "按时间倒序列出游戏目录下 Saves 中的 ZIP。",
        "ENTER TWICE: THE GAME RESTARTS WITH THE SAVE PICKED." => "按两次 Enter，以选定存档重启游戏。",
        "YOUR OLD SAVE IS ZIPPED INTO SAVES FIRST, SO IT IS KEPT." => "原存档会先打包到 Saves 中。",
        "RTX 40: 3X DLSS FRAME GEN THROUGH MFG UNLOCKER (A MOD)." => "通过 MFG Unlocker 模组在 RTX 40 上启用 3 倍 DLSS 帧生成。",
        "NO FLIP METERING ON RTX 40: PACING IS LESS EVEN THAN 2X." => "RTX 40 没有翻转节奏控制，帧间隔不如 2 倍均匀。",
        "IF THE CARD GIVES FEWER, 2X STAYS. APPLIES AT NEXT START." => "设备仅支持较低倍率时保留 2 倍，下次启动生效。",
        "A MOD, NOT OURS: DLSS FRAME GEN ON RTX 20 AND 30 CARDS." => "第三方模组，为 RTX 20 和 30 开启 DLSS 帧生成。",
        "ON: DOWNLOADED FROM ITS GITHUB, RUN WITH DLSS FRAME GEN." => "启用后从其 GitHub 下载，并随 DLSS 帧生成运行。",
        "NVIDIA DOES NOT SUPPORT IT. IF THE GAME FAILS, TURN IT OFF." => "NVIDIA 未提供支持，游戏运行异常时可关闭。",
        "NVIDIA DLSS FILES MISSING (ABOUT 70 MB FROM NVIDIA)." => "缺少 NVIDIA DLSS 文件，需要从 NVIDIA 下载约 70 MB。",
        "IN VICTORY PLAY, SAVE AND RESTART NOW TO DOWNLOAD." => "通过 victory play 启动时，保存并重启即可下载。",
        "FOR THE SCRIPT LAUNCHER, RUN GET-NVIDIA-DLSS.CMD." => "使用脚本启动时，请运行 GET-NVIDIA-DLSS.CMD。",
        "RESTART REQUIRED TO ENABLE FRAME GENERATION: THIS RUN" => "当前启动时未启用帧生成，需要重启。",
        "STARTED WITHOUT IT. SAVE AND RESTART NOW TURNS IT ON." => "选择“保存并立即重启”即可启用。",
        "AFTER THAT IT CHANGES, OR TURNS OFF, LIVE." => "启用后可以即时调整或关闭。",
        "THE SIZE THE GAME RENDERS AT. THE PICTURE IS 1920X1080." => "游戏的内部渲染分辨率，输出画面为 1920×1080。",
        "OTHER THAN 720 NEEDS DLSS: 720 QUALITY, 626 BALANCED, 540" => "720 以外需要 DLSS：720 质量，626 平衡，540",
        "PERFORMANCE, 360 ULTRA PERF. NO DLAA: IT STOPS THE GAME." => "性能，360 超高性能。DLAA 会导致游戏停止。",
        "BRIGHTENS DARK SCENE PIXELS BEFORE THE INTERFACE." => "在绘制界面前提亮游戏画面中的暗部像素。",
        "0% IS OFF, 100% IS THE MAXIMUM GRAY LIFT." => "0% 关闭，100% 为最大提亮幅度。",
        "APPLIES LIVE AND SAVES WITHOUT RESTARTING." => "即时生效并保存，无需重启。",
        "A LINE AT THE TOP SAYS WHAT HOLDS THE FRAME RATE BACK" => "屏幕顶部显示限制帧率的因素。",
        "(THE CARD, THE CPU, SHADERS STILL BEING MADE) AND WHAT" => "例如显卡、CPU 或尚在编译的着色器，并给出建议。",
        "MAY HELP. F2 TURNS IT ON OR OFF WHILE YOU PLAY." => "游戏中按 F2 开关。",
        "NVIDIA DLSS: THE GAME DRAWS A SMALLER PICTURE AND DLSS" => "游戏先以较低分辨率绘制，再由 NVIDIA DLSS 放大。",
        "UPSCALES IT. QUALITY LOOKS BEST, PERFORMANCE IS FASTER." => "质量模式画质最佳，性能模式速度更快。",
        "NEEDS AN RTX CARD. OFF: THE PICTURE AS THE GAME DRAWS IT." => "需要 RTX 显卡。关闭后显示游戏原始画面。",
        "ADDS FRAMES MADE BETWEEN THE GAME FRAMES: SMOOTHER" => "在游戏帧之间插入生成帧，使动作更平滑。",
        "MOTION, A LITTLE MORE DELAY ON YOUR INPUT. 2X SHOWS TWICE" => "输入延迟略有增加，2 倍模式将显示帧数翻倍。",
        "THE FRAMES. 3X AND MORE NEED AN RTX 50 CARD (OR A MOD)." => "3 倍及以上需要 RTX 50 显卡或模组。",
        "WHICH FRAME GENERATION: DLSS ON RTX 40 AND LATER, OR" => "RTX 40 及更新显卡可用 DLSS 帧生成。",
        "AMD FSR 3 ON OLDER CARDS (2X ONLY). AUTO PICKS THE ONE" => "较旧显卡可用 AMD FSR 3（仅 2 倍）。",
        "YOUR CARD RUNS." => "自动模式选择显卡支持的方案。",
        "ON: FRAME GENERATION PAUSES WHILE THE GAME PLAYS A MOVIE." => "开启后，播放影片时暂停帧生成。",
        "IN THE WORLD THE GAME WORKS ON A MOVIE NEARLY EVERY FRAME," => "游戏场景几乎每帧都会处理影片。",
        "SO ON MAY LEAVE FRAME GENERATION OFF THE WHOLE TIME." => "因此开启此选项可能使帧生成一直暂停。",
        "THE MOST FRAMES A SECOND SHOWN. 30 IS WHAT THE GAME RUNS" => "限制每秒显示的帧数。主机版为 30 帧。",
        "AT ON THE CONSOLE. A CAP KEEPS FRAMES EVEN AND THE CARD" => "限帧能让帧间隔更均匀，并降低显卡温度。",
        "COOLER. NONE: AS MANY AS THE PC MAKES." => "设为“无”时尽可能输出更多帧。",
        "THE LINE AT THE TOP OF THE SCREEN WITH THE FRAME RATE" => "在屏幕顶部显示帧率。",
        "AND THE TIME EACH FRAME TAKES." => "同时显示每帧耗时。",
        "A PANEL OF NUMBERS: FRAME TIMES, CARD AND MEMORY USE," => "显示帧耗时、显卡和显存用量等统计。",
        "WHAT WAS SKIPPED OR IS WAITED FOR. F3 TURNS IT ON OR" => "也显示跳过或等待的工作。",
        "OFF WHILE YOU PLAY." => "游戏中按 F3 开关。",
        "ON: THE GAME FILLS THE SCREEN IN A WINDOW WITH NO BORDER." => "开启后使用填满屏幕的无边框窗口。",
        "OFF: A NORMAL WINDOW YOU CAN MOVE AND RESIZE." => "关闭后使用可移动和调整大小的普通窗口。",
        "AUTO: CONTROLLER PROMPTS, KEYBOARD ONES WHEN MOUSE AND" => "自动模式默认显示手柄提示，启用键鼠时显示键盘提示。",
        "KEYBOARD IS ON. GAMEPAD, DUALSENSE: CONTROLLERS ONLY." => "手柄或 DualSense 模式仅使用手柄。",
        "KEYBOARD: THE GAME ALWAYS SEES THE KEYBOARD AND MOUSE." => "键盘模式始终向游戏提供键鼠输入。",
        "ON: THE MOUSE STAYS IN THE GAME WINDOW AND ITS POINTER" => "开启后把鼠标限制在游戏窗口内。",
        "IS HIDDEN WHILE YOU PLAY. OFF: THE POINTER STAYS FREE." => "游戏中隐藏指针，关闭后指针可自由移动。",
        "ON: PLAY WITH A KEYBOARD AND MOUSE (THE KEYS ARE IN KEY" => "开启后可使用键盘和鼠标，按键可在绑定菜单设置。",
        "BINDINGS), AND THE GAME SHOWS KEYBOARD PROMPTS." => "游戏会显示键盘操作提示。",
        "OFF: CONTROLLERS ONLY, WITH CONTROLLER PROMPTS." => "关闭后仅使用手柄并显示手柄提示。",
        "ENTER OPENS THE LIST OF ACTIONS AND THEIR KEYS, TO PUT" => "按 Enter 打开操作和对应按键的列表。",
        "ANOTHER KEY OR MOUSE BUTTON ON ONE. NEEDS MOUSE AND" => "可为操作重新绑定键盘或鼠标按键。",
        "KEYBOARD ON." => "需要先开启键鼠输入。",
        "ON: THE GAME SWINGS THE CAMERA BACK BEHIND A VEHICLE" => "开启后，驾驶时镜头自动回到载具后方。",
        "YOU DRIVE. OFF: THE CAMERA STAYS WHERE YOU TURNED IT." => "关闭后，镜头保留手动调整的方向。",
        "ON: AN ENGLISH KEYBOARD LAYOUT IS USED IN THE GAME" => "在游戏窗口中使用英文键盘布局。",
        "WINDOW, SO ANOTHER LANGUAGE INPUT DOES NOT TAKE THE KEYS." => "避免输入法拦截游戏按键。",
        "WHICH GRAPHICS CARD RUNS THE GAME, ON A PC WITH MORE" => "选择运行游戏的显卡，适用于有多张卡的电脑。",
        "THAN ONE. AUTO LETS WINDOWS AND THE GAME PICK." => "自动模式由 Windows 和游戏选择。",
        "WHICH CONSOLE THE GAME RUNS AS. SERIES X: MORE DETAIL AT" => "选择游戏运行时的主机模式。Series X 画面更细致。",
        "A BIGGER SIZE. SERIES S: LESS DETAIL, SMALLER, FASTER ON" => "Series S 画面细节和分辨率较低。",
        "SMALLER CARDS." => "在性能较弱的显卡上运行更快。",
        "THE SIZE THE GAME DRAWS AT AS A SERIES X. SMALLER IS" => "Series X 模式的渲染尺寸。分辨率越低越快。",
        "FASTER. 1080P TO 1440P: DRAWN AT 1080P, SHOWN AT 1440P." => "1080p 至 1440p：以 1080p 渲染，输出 1440p。",
        "THE DLSS MODEL THAT UPSCALES. DEFAULT: THE ONE THE GAME" => "选择用于放大的 DLSS 模型，默认使用游戏自带模型。",
        "SHIPS WITH. AUTO: WHAT NVIDIA ADVISES FOR THE DLSS MODE." => "自动模式采用 NVIDIA 对当前 DLSS 模式的建议。",
        "OR PICK ONE YOURSELF." => "也可手动指定模型。",
        "LIGHT FOR PLACES THE GAME LIGHTS WITH ITS RAY TRACING," => "关闭光追时，为原本由光追照亮的地方估算光照。",
        "MADE WITHOUT IT. HIGHER IS BRIGHTER IN SHADE." => "数值越大，阴影区域越亮。",
        "OFF: NONE, SO ROOMS AND SHADOWS ARE DARKER." => "关闭后，室内和阴影会更暗。",
        "ON: PLAIN GRAY LIGHT WHERE THE LIGHT ESTIMATE HAS NONE," => "光照估算缺失处使用中性灰色光照。",
        "IN PLACE OF A COLOURED CAST. NO EFFECT WITH RAY TRACING" => "可减少偏色。",
        "ON OR LIGHT ESTIMATE OFF." => "光追开启或光照估算关闭时无效。",
        "ON: REFLECTIONS GET A STAND-IN FOR WHAT THEY WOULD SHOW," => "开启后使用估算结果代替天空反射。",
        "IN PLACE OF THE SKY. IT CAN TAKE ODD COLOURS: OFF IF" => "可能出现偏色。",
        "REFLECTIONS LOOK WRONG." => "反射颜色异常时可关闭。",
        "THE MOST LIGHT THE FOG AND HAZE MAY HAVE. LOWER KEEPS" => "设置雾和薄霭的亮度上限。",
        "FOG FROM GLOWING TOO BRIGHT. NONE: AS THE GAME MAKES IT." => "降低数值可抑制过亮的雾，无上限时使用游戏原效果。",
        "THE RAY TRACING OF THE GAME: LIGHT, SHADOWS, REFLECTIONS." => "启用游戏自带的光追光照、阴影和反射。",
        "LOOKS BEST, BUT SLOWER, AND IT NEEDS MORE CARD MEMORY." => "画质更好，但更慢且需要更多显存。",
        "OFF: LIGHT ESTIMATE STANDS IN." => "关闭时由光照估算代替。",
        "ON: THE WATER GETS THE LIGHT OF ITS OWN DEPTH. OFF: THE" => "开启后，水面使用随深度变化的光照。",
        "WATER IS DARKER AND BLUER, A LITTLE FASTER." => "关闭后水面更暗、更蓝，速度略快。",
        "LEFT OUT: TWO STEPS OF THE GAME ARE SKIPPED, THE FACE" => "跳过面部重定位和热浪两项处理。",
        "RELOCATION AND THE HEAT HAZE. FASTER, AND THEY BROKE THE" => "跳过可加速，也可避免部分显卡上的画面错误。",
        "PICTURE ON SOME CARDS. RUN: THE GAME DOES BOTH." => "启用时游戏正常执行两项处理。",
        "ON: PIXELS HIDDEN BEHIND OTHERS ARE DROPPED BEFORE THEY" => "开启后，着色前丢弃被遮挡的像素，与主机一致。",
        "ARE COLOURED, AS ON THE CONSOLE. FASTER. OFF IS FOR" => "可以加速渲染。",
        "TESTS." => "关闭选项用于测试。",
        "ON: WHAT SHADERS WRITE INTO BIG BUFFERS STAYS ON THE" => "着色器写入大型缓冲区的结果保留在显卡上。",
        "CARD, NOT COPIED BACK TO THE PC EACH FRAME. FASTER." => "避免每帧复制回电脑，提高速度。",
        "OFF ONLY TO TEST A MISSING PART OF THE PICTURE." => "仅在排查画面缺失时关闭。",
        "ON: MEMORY THE GAME MAPS TWICE IS KEPT AS COPIES, NOT" => "开启后，以副本处理游戏重复映射的内存。",
        "AS WINDOWS VIEWS, WHICH FROZE THE GAME AT CUTS." => "使用 Windows 内存视图可能导致转场卡顿。",
        "ON: A TEXTURE STILL LOADING IS SHOWN WITH WHAT IS THERE," => "纹理尚未加载完成时，先显示已加载的内容。",
        "NOT WAITED FOR. FEWER STALLS, A BLURRY TEXTURE FOR A" => "减少因等待引起的卡顿。",
        "MOMENT." => "纹理可能短暂模糊。",
        "TEXTURES THE GAME PAINTS AGAIN WITHOUT SAYING SO ARE" => "设定检查游戏未显式通知的纹理重绘的频率。",
        "LOOKED AT THIS OFTEN. OFTENER SHOWS CHANGES SOONER," => "检查更频繁可以更快显示纹理变化，但更耗时。",
        "BUT COSTS TIME. OFF: THE USUAL CHECKS." => "关闭时沿用常规检查。",
        "SENDS THE DRAWING OF THE GAME TO THE CARD FROM A THREAD" => "应用自己的线程向显卡提交游戏绘制工作。",
        "OF OURS. HIGHER STAGES ARE FASTER, AND MAY SHOW BROKEN" => "较高级别更快，部分电脑可能出现三角形错乱。",
        "TRIANGLES ON SOME PCS: LOWER IT IF THEY DO." => "出现问题时可降低级别。",
        "STEPS THAT WAITED FOR THE CARD ON THE CPU ARE DONE ON THE" => "将原来由 CPU 等待显卡的步骤改为在显卡依次执行。",
        "CARD IN ORDER. HIGHER STAGES ARE FASTER: LOWER IT IF" => "较高的级别速度更快。",
        "THE PICTURE BREAKS." => "画面出现问题时请降低级别。",
        "ON: A FILL THAT READS WHAT A COPY JUST WROTE TAKES IT" => "填充操作可直接从显卡读取上一项复制的结果。",
        "FROM THE CARD, NOT AFTER A WAIT. FASTER ON SOME PCS." => "省去等待，有些电脑上速度更快。",
        "ON: THE WAITS BETWEEN GPU WORK COVER ONLY WHAT IS USED," => "GPU 工作之间的等待仅覆盖涉及的资源。",
        "NOT EVERYTHING. CAN BE FASTER. A TEST: OFF IF THE" => "可能提高速度。",
        "PICTURE BREAKS." => "出现画面错误时可关闭此实验性选项。",
        "DRAWS THE GAME HAS THE CARD WORK OUT ARE SENT IN BATCHES." => "将由显卡计算的间接绘制命令分批提交。",
        "HIGHER STAGES BATCH MORE: FASTER. LOWER IT IF PARTS OF" => "级别越高，批处理范围越大，速度越快。",
        "THE PICTURE GO MISSING." => "出现画面缺失时请降低级别。",
        "THE SMALLEST GAME BUFFER CHECKED FOR CHANGES ON THE CARD" => "设定改由显卡检查更新的游戏缓冲区最小大小。",
        "IN PLACE OF THE CPU. 64 CHECKS MORE OF THEM THERE: LESS" => "选 64 可在显卡上检查更多缓冲区。",
        "CPU TIME, MORE CARD MEMORY." => "减少 CPU 时间，但占用更多显存。",
        "ON: THE SMALL GRAPHICS HEAP OF THE GAME LIVES IN CARD" => "开启后，游戏的小型图形堆直接放在显存中。",
        "MEMORY IN PLACE, NOT AS COPIES. A TEST: OFF IF THE" => "减少复制。",
        "ON: THE DRAWING CALLS OF THE GAME ARE RECORDED ON OUR" => "开启后在应用自己的线程中记录游戏绘制命令。",
        "THREADS. USUALLY FASTER. FRAME GENERATION NEEDS IT, OR" => "通常可提高速度。",
        "ASYNC SUBMIT." => "帧生成需要启用此项或异步提交。",
        "HOW MANY PARTS OF THE GAME WORK ARE SENT TO THE CARD AS" => "设定每次合并提交给显卡的游戏工作段数。",
        "ONE. 8 SENDS FEWER, BIGGER PIECES: LESS CPU TIME." => "设为 8 时提交次数更少，每次工作量更大，可减少 CPU 用时。",
        "ON: WORK FOR THE CARD IS SENT FROM A THREAD OF OURS, IN" => "开启后由应用自己的线程依次向显卡提交工作。",
        "ORDER. LETS FRAME GENERATION RUN WITH THIN LISTS OFF." => "关闭精简命令列表后仍可使用帧生成。",
        "SAVES THESE SETTINGS AND STARTS THE GAME AGAIN WITH THEM." => "保存设置，并使用这些设置重启游戏。",
        "PROGRESS SINCE YOUR LAST GAME SAVE IS LOST." => "上次游戏存档之后的进度会丢失。",
        "SAVES THESE SETTINGS FOR THE NEXT START. EACH CHANGE IS" => "保存供下次启动使用。",
        "SAVED AS YOU MAKE IT TOO: THIS ONLY MAKES SURE." => "每次更改也会自动保存。",
        "DELETES YOUR SAVED SETTINGS: THE LAUNCHER DEFAULTS COME" => "删除已保存的设置，下次启动恢复默认值。",
        "BACK AT THE NEXT START. YOUR GAME SAVES ARE KEPT." => "游戏存档会保留。",
        "CLOSES THIS MENU. CHANGES ARE SAVED AS YOU MAKE THEM." => "关闭菜单，更改会在调整时自动保存。",
        "THE KEY OR MOUSE BUTTON PRESSED REPLACES THE LINE KEYS." => "按下的键盘或鼠标按键将替换选中行的绑定。",
        "ESC CANCELS. LEFT/RIGHT CHANGES THE SENSITIVITY." => "Esc 取消，左右键调整灵敏度。",
        "SAVED TO BINDINGS.INI AND USED AT ONCE." => "立即生效并保存到 bindings.ini。",
        _ => english,
    }
}

/// Supersample Chinese text so its smaller strokes survive at the overlay's
/// resolution. Give the ink nearly the full row height, leaving a row gap.
pub(super) fn paint(lines: &[String], scale: u32, format: DXGI_FORMAT, pitch: usize, out: &mut [u8]) {
    let translated: Vec<_> = lines.iter().enumerate().filter(|(_, line)| !line.is_ascii())
        .map(|(row, line)| (row, line.encode_utf16().collect::<Vec<_>>()))
        .collect();
    let Some(longest) = translated.iter().map(|(_, wide)| wide.len()).max() else { return };
    let row_height = (CELL.1 * scale) as usize;
    let ink_height = row_height - (scale as usize).div_ceil(2);
    let font_height = 4 * ink_height;
    let mask_width = (longest + 2) * font_height;
    let mask_height = font_height * 2;
    let rim = (RIM * scale) as usize;
    let available_width = size(scale).0 as usize - 2 * rim;
    let mut info = BITMAPINFO::default();
    info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    info.bmiHeader.biWidth = mask_width as i32;
    info.bmiHeader.biHeight = -(mask_height as i32);
    info.bmiHeader.biPlanes = 1;
    info.bmiHeader.biBitCount = 32;
    info.bmiHeader.biCompression = BI_RGB;
    let face: Vec<_> = "Microsoft YaHei UI".encode_utf16().chain([0]).collect();
    // SAFETY: the DC and its objects are local to this call. The DIB is read only after
    // flushing GDI, and its pixels remain valid until the bitmap is deleted.
    unsafe {
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        if dc.is_null() {
            return;
        }
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let font = CreateFontW(-(font_height as i32), 0, 0, 0, 400, 0, 0, 0,
            u32::from(GB2312_CHARSET), 0, 0, u32::from(NONANTIALIASED_QUALITY), 0, face.as_ptr());
        if !bitmap.is_null() && !bits.is_null() && !font.is_null() {
            let previous_bitmap = SelectObject(dc, bitmap);
            let previous_font = SelectObject(dc, font);
            let pixels = mask_width * mask_height;
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, 0x00ff_ffff);
            let bytes = if format == DXGI_FORMAT_R16G16B16A16_FLOAT { 8 } else { 4 };
            for (row, wide) in translated {
                std::ptr::write_bytes(bits.cast::<u32>(), 0, pixels);
                TextOutW(dc, 0, 0, wide.as_ptr(), wide.len() as i32);
                GdiFlush();
                let ink = std::slice::from_raw_parts(bits.cast::<u32>(), pixels);
                let mut top = mask_height;
                let mut bottom = 0;
                let mut right = 0;
                for (y, scanline) in ink.chunks_exact(mask_width).enumerate() {
                    if let Some(x) = scanline.iter().rposition(|pixel| pixel & 0x00ff_ffff != 0) {
                        top = top.min(y);
                        bottom = y + 1;
                        right = right.max(x + 1);
                    }
                }
                if right == 0 {
                    continue;
                }
                let source_height = bottom - top;
                let width = (right * ink_height).div_ceil(source_height).min(available_width);
                let dest_y = rim + row * row_height;
                for y in 0..ink_height {
                    let first_y = top + y * source_height / ink_height;
                    let last_y = top + ((y + 1) * source_height).div_ceil(ink_height);
                    for x in 0..width {
                        let first_x = x * right / width;
                        let last_x = ((x + 1) * right).div_ceil(width);
                        let covered: usize = (first_y..last_y).map(|sy| {
                            let start = sy * mask_width;
                            ink[start + first_x..start + last_x].iter()
                                .filter(|&&pixel| pixel & 0x00ff_ffff != 0).count()
                        }).sum();
                        if covered == 0 {
                            continue;
                        }
                        let samples = (last_x - first_x) * (last_y - first_y);
                        let at = (dest_y + y) * pitch + (rim + x) * bytes;
                        write_gray(&mut out[at..at + bytes], format, covered, samples);
                    }
                }
            }
            SelectObject(dc, previous_font);
            SelectObject(dc, previous_bitmap);
        }
        if !font.is_null() {
            DeleteObject(font);
        }
        if !bitmap.is_null() {
            DeleteObject(bitmap);
        }
        DeleteDC(dc);
    }
}

fn write_gray(pixel: &mut [u8], format: DXGI_FORMAT, covered: usize, samples: usize) {
    match format {
        DXGI_FORMAT_R10G10B10A2_UNORM => {
            let gray = ((covered * 1023 + samples / 2) / samples) as u32;
            let packed = 0xc000_0000 | (gray << 20) | (gray << 10) | gray;
            pixel.copy_from_slice(&packed.to_le_bytes());
        }
        DXGI_FORMAT_R16G16B16A16_FLOAT => {
            let gray = covered as f32 / samples as f32;
            // Positive normal half in (0, 1]. Bias the exponent and round the mantissa.
            let half = (((gray.to_bits() - 0x3800_0000) + 0x1000) >> 13) as u16;
            let [lo, hi] = half.to_le_bytes();
            pixel.copy_from_slice(&[lo, hi, lo, hi, lo, hi, 0, 0x3c]);
        }
        _ => {
            let gray = ((covered * 255 + samples / 2) / samples) as u8;
            pixel.copy_from_slice(&[gray, gray, gray, 255]);
        }
    }
}
