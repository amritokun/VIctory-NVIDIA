//! The F1 settings menu. F1 shows and hides it while our window has the
//! focus; Up/Down pick a setting, Left/Right change it, Enter runs the line
//! picked (save, save and restart, preload shaders, reset, close), Esc
//! closes. Preloading saves, ends this run and has the launcher make every
//! shader before the title starts again (`VICTORY_PRELOAD=1`, `victory
//! preload`); it asks for a second Enter first. While it is
//! shown the title sees no keyboard (`crate::SETTINGS_MENU_OPEN`, read by the
//! input module); a pad still works.
//!
//! The settings are read once at start, so a change is saved at once (as well as by the save
//! lines) to the file
//! `VICTORY_MENU_FILE` names (`scripts\play-foxhound.ps1` sets it to
//! `victory-settings.txt` in the repository's folder and applies it at every
//! start) and takes effect at the next start; "SAVE AND RESTART" starts the
//! launcher again (`VICTORY_MENU_PLAY`, with `VICTORY_MENU_ARGS`) and ends
//! this run. The `VICTORY_MENU_...` settings are the launcher's own choices
//! (DLSS mode, frame generation, frame rate, console, picture size), which it
//! turns into the layer's switches; the others are the switches themselves.
//!
//! In every build, as the stats panel is. Drawn as
//! that panel is: white text on a black box, copied onto the swap chain's
//! buffer, in the middle of the picture.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use windows::Win32::Graphics::Direct3D12::*;
use windows::Win32::Graphics::Dxgi::Common::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VK_DOWN, VK_ESCAPE, VK_F1, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};

use super::font::{self, colours, glyph, TextBox};
use super::{Host, HostList, transition};

const COLUMNS: u32 = 60;
const LANGUAGE: &str = "VICTORY_MENU_LANGUAGE";

type Text = (&'static str, &'static str);

const fn tr(en: &'static str, zh: &'static str) -> Text {
    (en, zh)
}

fn localized((en, zh): Text) -> &'static str {
    if chinese() { zh } else { en }
}

/// Chinese only when the user allows it and Windows has a font that can draw it.
fn chinese_for(supported: bool, language: Option<&str>) -> bool {
    supported && language != Some("en")
}

#[cfg(test)]
thread_local! {
    static CHINESE_HERE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

fn chinese() -> bool {
    #[cfg(test)]
    if let Some(on) = CHINESE_HERE.with(|value| value.get()) {
        return on;
    }
    chinese_for(font::supports_chinese(), std::env::var(LANGUAGE).ok().as_deref())
}
/// A label padded to `dots` dots of the box's width.
fn pad(label: &str, dots: u32) -> String {
    let mut out = label.to_owned();
    let mut used = font::width(label);
    while used + font::ASCII_WIDTH <= dots {
        out.push(' ');
        used += font::ASCII_WIDTH;
    }
    out
}
/// Lines of the box: a title, a help line, a blank, the settings shown, a
/// blank, what the line picked does (`ABOUT`, else blank), a note and the
/// repository's link.
const ROWS: usize = 20;
const LINES: u32 = ROWS as u32 + 9;
/// The action that preloads shaders, and what is said of it while it is picked.
const PRELOAD: usize = 2;
const ABOUT_PRELOAD: [Text; 3] = [
    tr("MAKES EVERY SHADER AHEAD, THEN STARTS THE GAME AGAIN.", "提前生成所有着色器，然后重新开始游戏。"),
    tr("TAKES A WHILE: MAYBE A LONG TIME, DEPENDING ON HARDWARE.", "需要一些时间，具体取决于硬件。"),
    tr("A LATER UPDATE OF THIS BUILD MAY NEED A NEW PRELOAD.", "此构建的后续更新可能需要重新预热。"),
];
/// The actions that export and import the game's save (`crate::save_share`), and what is said
/// of them while they are picked.
const EXPORT: usize = 4;
const IMPORT: usize = 5;
const ABOUT_EXPORT: [Text; 3] = [
    tr("MAKES A ZIP OF YOUR SAVE IN SAVES, IN THE FOLDER OF", "在游戏目录的 SAVES 文件夹中生成存档 ZIP，"),
    tr("GAME_SCARLETT_MASTER.EXE. SEND THAT ZIP TO SHARE IT.", "可发送该 ZIP 分享存档。"),
    tr("YOUR SAVE STAYS AS IT IS. GAME SETTINGS ARE LEFT OUT.", "原存档保持不变，不包含游戏设置。"),
];
const ABOUT_IMPORT: [Text; 3] = [
    tr("PUT A SAVE ZIP INTO SAVES, IN THE FOLDER OF", "把存档 ZIP 放入游戏目录的 SAVES 文件夹，"),
    tr("GAME_SCARLETT_MASTER.EXE, THEN PRESS ENTER HERE AND", "然后在这里按回车，"),
    tr("PICK IT FROM THE LIST. YOUR GAME SETTINGS ARE KEPT.", "从列表中选择。当前游戏设置会保留。"),
];
/// The list IMPORT SAVE opens: the saves in `Saves`, then a line back to the settings.
const PICK_TITLE: Text = tr("IMPORT SAVE                       ESC GOES BACK", "导入存档                        ESC 返回");
const PICK_HELP: Text = tr("UP/DOWN PICK  ENTER TWICE IMPORTS IT", "上下选择   按两次回车导入");
const PICK_NONE: Text = tr("  NONE YET: PUT A SAVE ZIP INTO SAVES IN THE GAME FOLDER", "  暂无存档：请把存档 ZIP 放入游戏目录的 SAVES");
const PICK_BACK: Text = tr("BACK TO THE SETTINGS", "返回设置");
const ABOUT_PICK: [Text; 3] = [
    tr("THE SAVE ZIPS IN SAVES, IN THE GAME FOLDER, NEWEST FIRST.", "显示游戏目录 SAVES 中的存档 ZIP，最新的在前。"),
    tr("ENTER TWICE: THE GAME RESTARTS WITH THE SAVE PICKED.", "按两次回车：游戏将使用所选存档重新启动。"),
    tr("YOUR OLD SAVE IS ZIPPED INTO SAVES FIRST, SO IT IS KEPT.", "原存档会先备份到 SAVES，因此不会丢失。"),
];
/// The note after the first Enter on a save in the list: the second one imports it.
const CONFIRM_IMPORT: Text = tr("ENTER AGAIN: IMPORT IT AND RESTART THE GAME", "再次回车：导入并重新启动游戏");
/// The longest save name shown in the list.
const IMPORT_NAME: usize = 56;

/// A save's file name as the menu's letters can show it.
fn shown_name(name: &str) -> String {
    name.chars()
        .map(|c| c.to_ascii_uppercase())
        .map(|c| if c.is_ascii() && glyph(c as u8) != glyph(b'#') { c } else { '-' })
        .take(IMPORT_NAME)
        .collect()
}

/// The setting that turns MFG Unlocker on, and what is said of it while it is picked.
const MFG: &str = "VICTORY_MFG_UNLOCKER";
const ABOUT_MFG: [Text; 3] = [
    tr("A MOD, NOT OURS: DLSS FRAME GEN ON RTX 20 AND 30 CARDS.", "第三方模组：在 RTX 20/30 上启用 DLSS 帧生成。"),
    tr("ON: DOWNLOADED FROM ITS GITHUB AT THE NEXT START, THEN RUN.", "开启后将在下次启动时从其 GitHub 下载并运行。"),
    tr("NVIDIA DOES NOT SUPPORT IT. IF THE GAME FAILS, TURN IT OFF.", "NVIDIA 不支持此功能。如果游戏失败，请关闭它。"),
];
/// The DLSS setting, and what is said while it is picked on in a start without NVIDIA's files.
const DLSS: &str = "VICTORY_MENU_DLSS";
const ABOUT_NO_DLSS: [Text; 3] = [
    tr("THE NVIDIA DLSS FILES ARE NOT ON THIS PC YET: THEY ARE", "此电脑尚未安装 NVIDIA DLSS 文件，将在下次启动时"),
    tr("DOWNLOADED FROM NVIDIA ON GITHUB AT THE NEXT START", "从 NVIDIA 的 GitHub 下载"),
    tr("(ABOUT 70 MB, ONCE). SAVE AND RESTART NOW DOES IT.", "（约 70 MB，仅一次）。保存并立即重启即可安装。"),
];
/// Frame generation that this run did not start with: it is made ready only at a start with it
/// on (a start with it ready but off held some PCs at 14 fps, #515, #574), so turning it on takes
/// a restart; a run started with it on changes it, or turns it off, live.
const ABOUT_FRAMEGEN_RESTART: [Text; 3] = [
    tr("RESTART REQUIRED TO ENABLE FRAME GENERATION: THIS RUN", "启用帧生成需要重启：本次运行启动时未开启，"),
    tr("STARTED WITHOUT IT. SAVE AND RESTART NOW TURNS IT ON.", "保存并立即重启即可开启。"),
    tr("AFTER THAT IT CHANGES, OR TURNS OFF, LIVE.", "之后可实时切换或关闭。"),
];
const FRAMEGEN: &str = "VICTORY_MENU_FRAMEGEN";
/// The console, and the picture row of each: only the one of the console picked is shown.
const CONSOLE: &str = "VICTORY_MENU_CONSOLE";
const X_RES: &str = "VICTORY_MENU_RES";
const S_RES: &str = "VICTORY_MENU_S_RES";
/// The Series S scene sizes and the DLSS mode of each (the picture is 1920x1080). Only DLSS
/// changes it: the title's own FidelityFX path from 540 stopped it at the start (0xc0000094,
/// a division by zero in the title, 2026-11-28), so with DLSS off the scene stays at 720.
const S_MODES: [(&str, &str); 5] =
    [("1080", "dlaa"), ("720", "quality"), ("626", "balanced"), ("540", "performance"), ("360", "ultraperformance")];
const ABOUT_S_RES: [Text; 3] = [
    tr("THE SIZE THE GAME RENDERS AT. THE PICTURE IS 1920X1080.", "游戏渲染分辨率，输出画面为 1920X1080。"),
    tr("OTHER THAN 720 NEEDS DLSS, AND SETS ITS MODE: 1080 DLAA, 720", "除 720 外需要 DLSS，并会设置模式：1080 DLAA、720"),
    tr("QUALITY, 626 BALANCED, 540 PERFORMANCE, 360 ULTRA PERF.", "质量、626 平衡、540 性能、360 超高性能。"),
];
/// The note after the first Enter on it: the second one does it.
const CONFIRM_PRELOAD: Text = tr("ENTER AGAIN: SAVE, CLOSE THE GAME AND PRELOAD", "再次回车：保存、关闭游戏并预热");
/// The last line of the box: where this build comes from.
const REPO: &str = "GITHUB.COM/TRUSTNO1-CODER/VICTORY-NVIDIA";
const RIM: u32 = 4;
const UPLOADS: usize = 4;

/// A setting: the variable, its bilingual name and values, and whether a change applies at once.
struct Item {
    var: &'static str,
    label: Text,
    values: &'static [(&'static str, Text)],
    live: bool,
}

const ON_UNSET: &[(&str, Text)] = &[("1", tr("ON", "开启")), ("", tr("OFF", "关闭"))];
const UNSET_ON: &[(&str, Text)] = &[("", tr("OFF", "关闭")), ("1", tr("ON", "开启"))];
const STAGES: &[(&str, Text)] = &[("2", tr("2", "2")), ("1", tr("1", "1")), ("0", tr("0 OFF", "0 关"))];

/// The first value of each is what the launcher starts with.
#[rustfmt::skip]
const ITEMS: &[Item] = &[
    // At the top: what holds the frame rate back, and what helps (panel.rs, `Advisor`; F2).
    Item { var: "VICTORY_ADVISOR", label: tr("WHAT LIMITS FPS (F2)", "什么限制帧率 (F2)"), values: &[("0", tr("OFF", "关闭")), ("1", tr("ON", "开启"))], live: true },
    // The launcher's own choices.
    Item { var: "VICTORY_MENU_DLSS", label: tr("DLSS", "DLSS"), values: &[("quality", tr("QUALITY", "质量")), ("balanced", tr("BALANCED", "平衡")), ("performance", tr("PERFORMANCE", "性能")), ("ultraperformance", tr("ULTRA PERFORMANCE", "超高性能")), ("dlaa", tr("DLAA (NATIVE)", "DLAA (原生)")), ("off", tr("OFF", "关闭"))], live: false },
    Item { var: "VICTORY_MENU_FRAMEGEN", label: tr("FRAME GENERATION", "帧生成"), values: &[("0", tr("OFF", "关闭")), ("2", tr("2X", "2X")), ("3", tr("3X", "3X")), ("4", tr("4X", "4X")), ("5", tr("5X", "5X")), ("6", tr("6X (MOST)", "6X (最高)"))], live: false },
    // DLSS Frame Generation where it runs (RTX 40 and later), else AMD's FSR 3 (2X only).
    Item { var: "VICTORY_MENU_FG_TYPE", label: tr("FRAME GEN TYPE", "帧生成类型"), values: &[("auto", tr("AUTO", "自动")), ("dlss", tr("DLSS", "DLSS")), ("fsr", tr("FSR 3 (OLDER CARDS)", "FSR 3 (老卡)"))], live: false },
    // Someone else's mod (apps\victory\src\play.rs): downloaded at the next start, then loaded.
    Item { var: MFG, label: tr("MFG UNLOCKER (MOD, RTX 20/30)", "MFG 解锁模组 (RTX 20/30)"), values: UNSET_ON, live: false },
    Item { var: "VICTORY_MENU_FPS", label: tr("FRAME RATE CAP", "帧率上限"), values: &[("1000", tr("NONE", "不限")), ("120", tr("120", "120")), ("60", tr("60", "60")), ("30", tr("30 (THE GAME)", "30 (游戏默认)"))], live: false },
    Item { var: "VICTORY_FPS_LINE", label: tr("FPS AT THE TOP", "顶部帧率"), values: &[("1", tr("ON", "开启")), ("0", tr("OFF", "关闭"))], live: true },
    Item { var: "VICTORY_PANEL", label: tr("STATS PANEL (F3)", "性能面板 (F3)"), values: &[("0", tr("OFF", "关闭")), ("1", tr("ON", "开启"))], live: true },
    Item { var: "VICTORY_FULLSCREEN", label: tr("FULLSCREEN (NO BORDER)", "无边框全屏"), values: UNSET_ON, live: false },
    Item { var: "VICTORY_MOUSE_CAPTURE", label: tr("MOUSE CAPTURE", "锁定鼠标"), values: UNSET_ON, live: false },
    // Keys and sensitivity in bindings.ini in %LOCALAPPDATA%\victory (apps\victory\src\play.rs).
    Item { var: "VICTORY_MNK", label: tr("MOUSE AND KEYBOARD", "鼠标键盘"), values: UNSET_ON, live: false },
    Item { var: "VICTORY_IME_ENGLISH", label: tr("ENGLISH KEYBOARD", "英文输入法"), values: UNSET_ON, live: false },
    Item { var: LANGUAGE, label: tr("MENU LANGUAGE", "菜单语言"), values: &[("auto", tr("AUTO", "自动")), ("en", tr("ENGLISH", "English")), ("zh", tr("CHINESE", "中文"))], live: false },
    Item { var: BINDS, label: tr("KEY BINDINGS", "键位设置"), values: &[("", tr("ENTER OPENS", "回车打开"))], live: false },
    Item { var: "VICTORY_MENU_CONSOLE", label: tr("CONSOLE", "主机型号"), values: &[("series-x", tr("SERIES X", "X 机型")), ("series-s", tr("SERIES S (FASTER)", "S 机型 (更快)"))], live: false },
    Item { var: X_RES, label: tr("SERIES X PICTURE", "X 机型画面"), values: &[("1440", tr("2560X1440", "2560X1440")), ("1080to1440", tr("1080P TO 1440P", "1080P 转 1440P")), ("4k", tr("3840X2160", "3840X2160"))], live: false },
    // In place of SERIES X PICTURE when CONSOLE is Series S.
    Item { var: S_RES, label: tr("SERIES S PICTURE", "S 机型画面"), values: &[("1080", tr("1920X1080 (DLAA)", "1920X1080 (DLAA)")), ("720", tr("1280X720 (THE GAME)", "1280X720 (游戏默认)")), ("626", tr("1113X626", "1113X626")), ("540", tr("960X540", "960X540")), ("360", tr("640X360 (FASTEST)", "640X360 (最快)"))], live: false },
    // The layer's switches.
    Item { var: "VICTORY_DLSS_PRESET", label: tr("DLSS MODEL", "DLSS 模型"), values: &[("", tr("DEFAULT", "默认")), ("k", tr("K", "K")), ("j", tr("J", "J")), ("m", tr("M", "M")), ("l", tr("L", "L"))], live: false },
    Item { var: "VICTORY_AMBIENT", label: tr("LIGHT ESTIMATE", "环境光估算"), values: &[("0.8", tr("0.8", "0.8")), ("1", tr("1", "1")), ("0.5", tr("0.5", "0.5")), ("", tr("OFF", "关闭"))], live: false },
    Item { var: "VICTORY_PROBE_NEUTRAL", label: tr("NEUTRAL PROBE LIGHT", "中性探针光"), values: &[("0.3", tr("ON", "开启")), ("0", tr("OFF", "关闭"))], live: false },
    Item { var: "VICTORY_AMBIENT_SPECULAR", label: tr("REFLECTION ESTIMATE", "反射估算"), values: ON_UNSET, live: false },
    Item { var: "VICTORY_AMBIENT_AIR", label: tr("FOG CAP", "雾效上限"), values: &[("1.5", tr("1.5", "1.5")), ("1", tr("1", "1")), ("2", tr("2", "2")), ("", tr("NONE", "不限"))], live: false },
    Item { var: "VICTORY_BVH_BUILDER", label: tr("RAY TRACING", "光线追踪"), values: UNSET_ON, live: false },
    // On unless 0: a file saved by an earlier version holds an empty value or 1.
    Item { var: "VICTORY_WATER_LIGHT", label: tr("WATER LIGHT", "水面光照"), values: &[("", tr("ON", "开启")), ("0", tr("OFF", "关闭"))], live: false },
    Item { var: "VICTORY_LEAVE_OUT", label: tr("FACE RELOCATION AND HEAT HAZE", "面重定位与热浪"), values: &[("02384a60fda6f2d0,731a39171b568298", tr("LEFT OUT", "跳过")), ("", tr("RUN (SLOWER, SMEARS)", "运行 (更慢且拖影)"))], live: false },
    Item { var: "VICTORY_EARLY_DEPTH", label: tr("EARLY DEPTH TEST", "提前深度测试"), values: ON_UNSET, live: false },
    Item { var: "VICTORY_WC_NO_BACK", label: tr("SKIP BIG COPY-BACKS", "跳过大块回拷"), values: ON_UNSET, live: false },
    Item { var: "VICTORY_SOFT_VIEWS", label: tr("SOFT VIEWS (NO CUT FREEZES)", "软视图 (过场不冻结)"), values: &[("copies", tr("ON", "开启")), ("", tr("OFF", "关闭"))], live: false },
    Item { var: "VICTORY_TEXTURE_NO_WAIT", label: tr("TEXTURE NO WAIT", "纹理不等候上传"), values: ON_UNSET, live: false },
    Item { var: "VICTORY_RELAY", label: tr("RELAY (SPEED, TRIANGLES)", "中继 (速度/三角面)"), values: STAGES, live: false },
    Item { var: "VICTORY_CARD_STEPS", label: tr("CARD STEPS", "显卡步进"), values: STAGES, live: false },
    Item { var: "VICTORY_PLACED_FILLS", label: tr("CONSTANTS AFTER PLACED COPIES", "放置拷贝后的常量"), values: UNSET_ON, live: false },
    Item { var: "VICTORY_INDIRECT_BATCH", label: tr("INDIRECT BATCH", "间接批处理"), values: STAGES, live: false },
    Item { var: "VICTORY_CARD_BUFFERS_MIN_KB", label: tr("CARD COMPARES FROM (KB)", "显卡比对起点 (KB)"), values: &[("64", tr("64", "64")), ("1024", tr("1024", "1024"))], live: false },
    Item { var: "VICTORY_PORT_CONSTANTS", label: tr("CONSTANTS HEAP IN PLACE", "常量堆原地更新"), values: UNSET_ON, live: false },
    // THIN records the title list calls on our threads: switches for it and for what goes with it.
    // Faces without skin come from the first start, before the pipelines are made, with THIN on or off
    // (PR 66: RTX 5070, 5070 Ti and 5080); on a Ryzen 5 9600X with an RTX 5080 THIN was the faster
    // (23.6 frames a second against 21.1, warm cache). Frame generation needs the line of submissions:
    // without THIN, ASYNC SUBMIT gives it.
    Item { var: "VICTORY_THIN", label: tr("THIN LISTS", "THIN 列表"), values: ON_UNSET, live: false },
    Item { var: "VICTORY_JOIN_PARTS", label: tr("JOIN PARTS", "合并提交份数"), values: &[("8", tr("8", "8")), ("", tr("1 (OFF)", "1 (关)"))], live: false },
    Item { var: "VICTORY_ASYNC_SUBMIT", label: tr("ASYNC SUBMIT (FRAME GEN WITHOUT THIN)", "异步提交 (无 THIN 时帧生成)"), values: UNSET_ON, live: false },
];
/// The lines after the settings.
const ACTIONS: [Text; 7] = [
    tr("SAVE AND RESTART NOW", "保存并立即重启"),
    tr("SAVE FOR NEXT START", "保存 (下次启动生效)"),
    tr("PRELOAD SHADERS (RESTARTS THE GAME)", "预加载着色器 (重启游戏)"),
    tr("RESET ALL TO PLAY DEFAULTS", "恢复默认设置"),
    tr("EXPORT SAVE (TO SAVES IN THE GAME FOLDER)", "导出存档 (到 SAVES)"),
    tr("IMPORT SAVE (PICK FROM SAVES)", "导入存档 (从 SAVES 选)"),
    tr("CLOSE", "关闭菜单"),
];
/// The setting that opens the list of key bindings.
const BINDS: &str = "VICTORY_MENU_KEY_BINDINGS";
const BINDS_TITLE: Text = tr("KEY BINDINGS                      ESC GOES BACK", "键位设置                        ESC 返回");
const BINDS_HELP: Text = tr("UP/DOWN PICK  ENTER, THEN A KEY OR MOUSE BUTTON", "上下选择   回车后按一个键或鼠标键");
const BINDS_BACK: Text = tr("BACK TO THE SETTINGS", "返回设置");
const BINDS_OFF: Text = tr("TURN ON MOUSE AND KEYBOARD AND RESTART FIRST", "请先开启鼠标键盘并重启游戏");
const ABOUT_BINDS: [Text; 3] = [
    tr("THE KEY OR MOUSE BUTTON PRESSED REPLACES THE LINE KEYS.", "按下的键或鼠标键会替换这一行。"),
    tr("ESC CANCELS. LEFT/RIGHT CHANGES THE SENSITIVITY.", "ESC 取消。左右键调整灵敏度。"),
    tr("SAVED TO BINDINGS.INI AND USED AT ONCE.", "已保存到 BINDINGS.INI，立即生效。"),
];

fn get(var: &str) -> String {
    std::env::var(var).unwrap_or_default()
}

/// Where the menu saves: the file `VICTORY_MENU_FILE` names (`victory play` sets it); else,
/// however the game was started (a script, another launcher), the one `victory play` reads at
/// every start, `victory-settings.txt` in `VICTORY_HOME` or `%LOCALAPPDATA%\victory`.
fn settings_file() -> Option<std::path::PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(std::path::PathBuf::from);
    set("VICTORY_MENU_FILE")
        .or_else(|| set("VICTORY_HOME").map(|home| home.join("victory-settings.txt")))
        .or_else(|| set("LOCALAPPDATA").map(|base| base.join("victory").join("victory-settings.txt")))
}

/// The first start of a new victory.exe: the seconds it plays before it starts
/// again by itself (`VICTORY_WARMUP_RESTART`, set by the launcher while the exe
/// has no mark under `%LOCALAPPDATA%\victory\warmed`). On the RTX 5070, every
/// new build's first run stayed at a flat 14 fps (Present ~40 ms) for as long as
/// it ran, and every later run was normal (27-29 fps), even after a first run of
/// 45 seconds; a copy of an exe already run was fast at once (2026-11-27). Likely
/// the driver's cache of the program; not ours to fix, so it is run through once.
/// Draws in a frame from which the warm-up's time counts: the game's scenes
/// (loading into the world: about 300, in the world: thousands), not its
/// title screen and menus (about 10).
const SCENE_DRAWS: u64 = 100;

pub(crate) fn warmup_seconds() -> Option<u64> {
    get("VICTORY_WARMUP_RESTART").parse().ok().filter(|s| *s > 0)
}

/// Marks this victory.exe as warmed up, whether it went down. Only a
/// written mark can end the warm-up: the launcher arms a new one whenever
/// none exists (`apps/victory/src/play.rs`, `warmup_mark`), so the write's
/// result is what decides whether the restart is safe to do.
fn mark_written(mark: &std::path::Path) -> bool {
    if let Some(dir) = mark.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    std::fs::write(mark, "this victory.exe was warmed up (its first start, then a restart)\r\n").is_ok()
}

/// The start's notice lines for the warm-up start ([`warmup_seconds`]).
pub(crate) fn warmup_notice(seconds: u64) -> Vec<String> {
    vec![
        "FIRST START OF THIS VERSION: A ONE-TIME WARM-UP".to_owned(),
        format!("THE GAME RESTARTS BY ITSELF {seconds} SECONDS AFTER IT"),
        "LOADS INTO THE GAME (PRESS A AT THE TITLE SCREEN)".to_owned(),
        "THIS HAPPENS ONCE PER NEW VERSION, AND IS NEEDED:".to_owned(),
        "WITHOUT IT THE FIRST RUN STAYS AT ABOUT 14 FPS".to_owned(),
        String::new(),
    ]
}

/// Starts `command_line` in a console window of its own, with that console's input and output.
/// (`std::process::Command` always hands its child this process's standard handles: the restarted
/// launcher then wrote into the old launcher's pipe and log, not its own window, and kept the old
/// launcher waiting on that pipe.)
fn new_console(command_line: &str) -> std::io::Result<()> {
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{CREATE_NEW_CONSOLE, CreateProcessW, PROCESS_INFORMATION, STARTUPINFOW};
    let mut line: Vec<u16> = command_line.encode_utf16().chain(Some(0)).collect();
    // SAFETY: plain structs, zero is their empty value.
    let mut startup: STARTUPINFOW = unsafe { std::mem::zeroed() };
    startup.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
    let mut process: PROCESS_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: `line` is a writable, terminated UTF-16 string; no handles inherited; this
    // process's environment and folder.
    let made = unsafe {
        CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NEW_CONSOLE,
            std::ptr::null(),
            std::ptr::null(),
            &startup,
            &mut process,
        )
    };
    if made == 0 {
        return Err(std::io::Error::last_os_error());
    }
    // SAFETY: the two handles CreateProcessW gave, closed once.
    unsafe {
        CloseHandle(process.hThread);
        CloseHandle(process.hProcess);
    }
    Ok(())
}

/// Whether a change of `item` shows at once. Frame generation does when this run started with
/// it ready (the launcher asks for that whenever Streamline is there).
fn live(item: &Item) -> bool {
    item.live || (item.var == "VICTORY_MENU_FRAMEGEN" && crate::streamline::framegen_live())
}

/// Whether the frame-rate line is shown at the top while the menu is closed
/// (`VICTORY_FPS_LINE=0`: not; the menu changes it).
fn fps_line_on() -> &'static AtomicBool {
    static ON: OnceLock<AtomicBool> = OnceLock::new();
    ON.get_or_init(|| AtomicBool::new(std::env::var_os("VICTORY_FPS_LINE").is_none_or(|v| v != "0")))
}

/// That line: the frames rendered a second and, while frame generation shows more, those shown.
fn fps_line() -> Option<String> {
    if !fps_line_on().load(Ordering::Relaxed) {
        return None;
    }
    // The stats panel has that corner (F3), and says the same.
    if super::panel::shown().load(Ordering::Relaxed) {
        return None;
    }
    let fps = f64::from(super::METER_FPS_TENTHS.load(Ordering::Relaxed)) / 10.0;
    if fps <= 0.0 {
        return None;
    }
    Some(match crate::streamline::shown_per_frame() {
        1 => format!("FPS: {fps:.1}"),
        per => format!("FPS: {fps:.1}  FG: {:.1}", fps * f64::from(per)),
    })
}

/// The index of `value` among the item's values (an unknown value: shown as
/// itself, at the end).
fn index_of(item: &Item, value: &str) -> Option<usize> {
    item.values.iter().position(|(v, _)| *v == value)
}

/// What the menu shows for `value`: its label, an unknown value as itself,
/// and a value the launcher did not set (a start without play.ps1) as
/// "NOT SET" rather than a blank.
fn shown_value(item: &Item, value: &str) -> String {
    match index_of(item, value) {
        Some(i) => localized(item.values[i].1).to_owned(),
        None if value.is_empty() => localized(tr("NOT SET", "未设置")).to_owned(),
        None => value.to_ascii_uppercase(),
    }
}

/// Keys pressed, gathered on a thread of their own every 10 ms: a frame
/// lasts 50 ms and more, and a short press would fall between two frames.
fn keys() -> &'static Mutex<Vec<u16>> {
    static KEYS: OnceLock<Mutex<Vec<u16>>> = OnceLock::new();
    KEYS.get_or_init(|| {
        let _ = std::thread::Builder::new().name("settings menu keys".into()).spawn(|| {
            const WATCHED: [u16; 7] = [VK_F1, VK_UP, VK_DOWN, VK_LEFT, VK_RIGHT, VK_RETURN, VK_ESCAPE];
            let mut was = [false; WATCHED.len()];
            loop {
                std::thread::sleep(Duration::from_millis(10));
                let mut process = 0;
                // SAFETY: plain queries; room for the answer.
                unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut process) };
                let ours = process == std::process::id();
                for (i, &vk) in WATCHED.iter().enumerate() {
                    // SAFETY: a plain query.
                    let down = ours && unsafe { GetAsyncKeyState(i32::from(vk)) } < 0;
                    if down && !was[i] {
                        keys().lock().unwrap_or_else(|e| e.into_inner()).push(vk);
                    }
                    was[i] = down;
                }
            }
        });
        Mutex::new(Vec::new())
    })
}

/// The box: `COLUMNS` ASCII letters wide, whatever the language.
const BOX: TextBox = TextBox { columns: COLUMNS as u32, lines: LINES, rim: RIM };

/// The box's size in pixels.
fn size(scale: u32) -> (u32, u32) {
    BOX.size(chinese(), scale)
}

fn painted(lines: &[String], scale: u32, colours: [&[u8]; 2], pitch: usize) -> Vec<u8> {
    BOX.paint(lines, chinese(), scale, colours, pitch)
}

struct Buffers {
    format: DXGI_FORMAT,
    scale: u32,
    pitch: u32,
    uploads: Vec<(ID3D12Resource, *mut u8)>,
    card: ID3D12Resource,
    turn: usize,
    fresh: bool,
    /// The card's buffer was copied into before (it is in the copy-source state;
    /// at first it is in the common state, promoted by the first copy).
    used: bool,
}

// SAFETY: free-threaded resources, and memory only written under the presenter's lock.
unsafe impl Send for Buffers {}

impl Buffers {
    fn new(host: &Host, format: DXGI_FORMAT, scale: u32) -> Option<Buffers> {
        let (width, height) = size(scale);
        let pitch = (width * colours(format)?[0].len() as u32).next_multiple_of(256);
        let bytes = u64::from(pitch) * u64::from(height);
        let uploads = (0..UPLOADS).map(|_| host.upload_buffer(bytes)).collect::<Option<Vec<_>>>()?;
        let heap = D3D12_HEAP_PROPERTIES { Type: D3D12_HEAP_TYPE_DEFAULT, ..Default::default() };
        let desc = D3D12_RESOURCE_DESC {
            Dimension: D3D12_RESOURCE_DIMENSION_BUFFER,
            Width: bytes,
            Height: 1,
            DepthOrArraySize: 1,
            MipLevels: 1,
            SampleDesc: DXGI_SAMPLE_DESC { Count: 1, Quality: 0 },
            Layout: D3D12_TEXTURE_LAYOUT_ROW_MAJOR,
            ..Default::default()
        };
        let mut card: Option<ID3D12Resource> = None;
        // SAFETY: plain creation of a buffer.
        unsafe {
            host.device
                .CreateCommittedResource(&heap, D3D12_HEAP_FLAG_NONE, &desc, D3D12_RESOURCE_STATE_COMMON, None, &mut card)
                .ok()?;
        }
        Some(Buffers { format, scale, pitch, uploads, card: card?, turn: 0, fresh: false, used: false })
    }

    fn write(&mut self, lines: &[String]) {
        let Some(colours) = colours(self.format) else { return };
        let picture = painted(lines, self.scale, colours, self.pitch as usize);
        self.turn = (self.turn + 1) % UPLOADS;
        // SAFETY: a mapped upload buffer of the picture's size, which the card read frames ago.
        unsafe { std::ptr::copy_nonoverlapping(picture.as_ptr(), self.uploads[self.turn].1, picture.len()) };
        self.fresh = true;
    }
}

/// The menu of a presenter.
pub(super) struct Menu {
    /// The values chosen, by item (as at start until changed).
    values: Vec<String>,
    /// The values at start.
    started: Vec<String>,
    /// The line picked: an item, or an action after them.
    at: usize,
    note: String,
    changed: bool,
    /// What the buffer holds: the frame-rate line, or (none) the menu's lines.
    painted: Option<String>,
    buffers: Option<Buffers>,
    failed: bool,
    /// The saves in `Saves` that can be imported (read when the menu opens), and the line
    /// picked in their list (`imports.len()`: the line back), shown while `picking`.
    imports: Vec<String>,
    import_at: usize,
    picking: bool,
    /// The key bindings list, while it is shown.
    binds: Option<binds::Binds>,
}

impl Menu {
    pub(super) fn new() -> Menu {
        // Start the key thread now: F1 must be seen while the menu is closed.
        let _ = keys();
        // `VICTORY_MENU_OPEN=1`: shown from the start (to look at it in a run nobody presses keys in).
        if std::env::var_os("VICTORY_MENU_OPEN").is_some_and(|v| v == "1") {
            crate::SETTINGS_MENU_OPEN.store(true, Ordering::Relaxed);
        }
        let values: Vec<String> = ITEMS.iter().map(|i| get(i.var)).collect();
        Menu { started: values.clone(), values, at: 0, note: String::new(), changed: true, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None }
    }

    fn open() -> bool {
        crate::SETTINGS_MENU_OPEN.load(Ordering::Relaxed)
    }

    /// The value of the setting `var` as the menu holds it now.
    fn value(&self, var: &str) -> &str {
        ITEMS.iter().position(|i| i.var == var).map_or("", |i| self.values[i].as_str())
    }

    /// Row `row` is left out: the picture row of the console not picked.
    fn hidden(&self, row: usize) -> bool {
        let series_s = self.value(CONSOLE) == "series-s";
        ITEMS.get(row).is_some_and(|i| if series_s { i.var == X_RES } else { i.var == S_RES })
    }

    /// The rows shown, settings then actions.
    fn rows(&self) -> Vec<usize> {
        (0..ITEMS.len() + ACTIONS.len()).filter(|r| !self.hidden(*r)).collect()
    }

    /// The row shown `step` (+1 / -1) from the one picked, round the ends.
    fn step(&self, step: isize) -> usize {
        let rows = self.rows();
        let n = rows.len() as isize;
        match rows.iter().position(|r| *r == self.at) {
            Some(p) => rows[(p as isize + step).rem_euclid(n) as usize],
            None => rows.iter().copied().find(|r| *r > self.at).unwrap_or(rows[0]),
        }
    }

    fn lines(&self) -> Vec<String> {
        if self.picking {
            return self.pick_lines();
        }
        if let Some(b) = &self.binds {
            return self.bind_lines(b);
        }
        let rows = self.rows();
        let total = rows.len();
        let at = rows.iter().position(|r| *r == self.at).unwrap_or(0);
        let first = at.saturating_sub(ROWS / 2).min(total.saturating_sub(ROWS));
        let mut out = vec![
            localized(tr("SETTINGS                       F1 OR ESC CLOSES", "设置                          F1 或 ESC 关闭")).to_owned(),
            localized(tr("UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER DOES IT", "上下选择   左右切换   回车确认")).to_owned(),
            String::new(),
        ];
        for &row in &rows[first..(first + ROWS).min(total)] {
            let cursor = if row == self.at { '>' } else { ' ' };
            let line = if let Some(item) = ITEMS.get(row) {
                let value = &self.values[row];
                let shown = shown_value(item, value);
                let mark = if *value != self.started[row] { if live(item) { localized(tr(" *LIVE", " *实时")) } else { localized(tr(" *", " *")) } } else if live(item) { localized(tr(" LIVE", " 实时")) } else { "" };
                format!("{cursor} {} < {shown} >{mark}", pad(localized(item.label), 27 * font::ASCII_WIDTH))
            } else {
                format!("{cursor} {}", localized(ACTIONS[row - ITEMS.len()]))
            };
            out.push(line.chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        let about = if self.at == ITEMS.len() + PRELOAD {
            ABOUT_PRELOAD
        } else if self.at == ITEMS.len() + EXPORT {
            ABOUT_EXPORT
        } else if self.at == ITEMS.len() + IMPORT {
            ABOUT_IMPORT
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == MFG) {
            ABOUT_MFG
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == S_RES) {
            ABOUT_S_RES
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == DLSS)
            && !matches!(self.values[self.at].as_str(), "" | "off")
            && std::env::var_os("VICTORY_STREAMLINE_DIR").is_none()
        {
            ABOUT_NO_DLSS
        } else if ITEMS.get(self.at).is_some_and(|i| i.var == FRAMEGEN && !live(i))
            && !matches!(self.values[self.at].as_str(), "" | "0")
        {
            ABOUT_FRAMEGEN_RESTART
        } else {
            [tr("", ""); 3]
        };
        out.extend(about.iter().map(|l| localized(*l).to_owned()));
        out.push(if self.note.is_empty() { localized(tr("* = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE", "* = 已更改：下次启动生效，实时项除外")).to_owned() } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    /// The list KEY BINDINGS opens, in the box's lines.
    fn bind_lines(&self, b: &binds::Binds) -> Vec<String> {
        let mut out = vec![localized(BINDS_TITLE).to_owned(), localized(BINDS_HELP).to_owned(), String::new()];
        let total = binds::ROWS.len() + 1;
        let first = b.at.saturating_sub(ROWS / 2).min(total.saturating_sub(ROWS));
        for row in first..(first + ROWS).min(total) {
            let cursor = if row == b.at { '>' } else { ' ' };
            let line = match binds::ROWS.get(row) {
                Some((name, label)) => {
                    let value = b.value(name);
                    format!("{cursor} {} {}", pad(localized(*label), 27 * font::ASCII_WIDTH), if value.is_empty() { localized(tr("NONE", "无")) } else { &value })
                }
                None => format!("{cursor} {}", localized(BINDS_BACK)),
            };
            out.push(line.chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        out.extend(ABOUT_BINDS.iter().map(|l| localized(*l).to_owned()));
        out.push(if self.note.is_empty() { localized(tr("* = CHANGED: APPLIES AT THE NEXT START UNLESS LIVE", "* = 已更改：下次启动生效，实时项除外")).to_owned() } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    /// While a binding waits for its key: the key or button pressed is written.
    fn hear_binding(&mut self) {
        let Some(b) = self.binds.as_mut() else { return };
        let Some(vk) = b.heard() else { return };
        let (name, label) = binds::ROWS[b.at];
        let key = binds::name(vk);
        self.note = if b.set(name, &key) { format!("{}: {}", localized(label), key.to_ascii_uppercase()) } else { localized(tr("COULD NOT SAVE BINDINGS.INI", "无法保存 BINDINGS.INI")).to_owned() };
        self.note = self.note.chars().take(COLUMNS as usize).collect();
        self.changed = true;
    }

    /// The list IMPORT SAVE opens, in the box's lines.
    fn pick_lines(&self) -> Vec<String> {
        let mut out = vec![localized(PICK_TITLE).to_owned(), localized(PICK_HELP).to_owned(), String::new()];
        if self.imports.is_empty() {
            out.push(localized(PICK_NONE).to_owned());
        }
        let rows = ROWS - (out.len() - 3);
        let total = self.imports.len() + 1;
        let first = self.import_at.saturating_sub(rows / 2).min(total.saturating_sub(rows));
        for row in first..(first + rows).min(total) {
            let cursor = if row == self.import_at { '>' } else { ' ' };
            let name = self.imports.get(row).map_or_else(|| localized(PICK_BACK).to_owned(), |n| shown_name(n));
            out.push(format!("{cursor} {name}").chars().take(COLUMNS as usize).collect());
        }
        while out.len() < 3 + ROWS {
            out.push(String::new());
        }
        out.push(String::new());
        out.extend(ABOUT_PICK.iter().map(|l| localized(*l).to_owned()));
        out.push(if self.note.is_empty() { if chinese() { format!("{} 个存档在 SAVES", self.imports.len()) } else { format!("{} IN SAVES", self.imports.len()) } } else { self.note.clone() });
        out.push(REPO.to_owned());
        out
    }

    /// Changes item `i` by `step` (+1 / -1) through its values.
    fn change(&mut self, i: usize, step: isize) {
        let item = &ITEMS[i];
        let n = item.values.len() as isize;
        let now = index_of(item, &self.values[i]).map_or(-1, |x| x as isize);
        let next = if now < 0 { if step > 0 { 0 } else { n - 1 } } else { (now + step).rem_euclid(n) };
        self.values[i] = item.values[next as usize].0.to_owned();
        if live(item) {
            self.apply_live(i);
        }
        self.note.clear();
        if item.var == FRAMEGEN && !live(item) && !matches!(self.values[i].as_str(), "" | "0") {
            localized(tr("RESTART REQUIRED TO ENABLE FRAME GENERATION", "启用帧生成需要重启")).clone_into(&mut self.note);
        }
        self.match_series_s(item.var);
    }

    /// On Series S the scene's size and DLSS's mode are one choice: a change of either
    /// (`changed`) sets the other. DLSS off is the game's 720, and 720 picked leaves it off.
    fn match_series_s(&mut self, changed: &str) {
        let (Some(dlss), Some(res)) = (ITEMS.iter().position(|i| i.var == DLSS), ITEMS.iter().position(|i| i.var == S_RES)) else {
            return;
        };
        if self.value(CONSOLE) != "series-s" {
            return;
        }
        let off = matches!(self.values[dlss].as_str(), "" | "off");
        if changed == DLSS {
            let size = S_MODES.iter().find(|(_, m)| *m == self.values[dlss]).map_or("720", |(s, _)| *s);
            size.clone_into(&mut self.values[res]);
        } else if changed == S_RES
            && !(off && self.values[res] == "720")
            && let Some((_, mode)) = S_MODES.iter().find(|(s, _)| *s == self.values[res])
        {
            (*mode).clone_into(&mut self.values[dlss]);
        }
    }

    /// A setting the build reads at each use: changed in this run's environment at once.
    fn apply_live(&self, i: usize) {
        let (var, value) = (ITEMS[i].var, &self.values[i]);
        // SAFETY: the variables changed here are read by this build with
        // std::env::var at each use; Windows' environment block is locked by
        // the process heap's routines, and std holds its own lock.
        unsafe {
            if value.is_empty() {
                std::env::remove_var(var);
            } else {
                std::env::set_var(var, value);
            }
        }
        match var {
            // Off (0) or the frames shown for each one rendered, from the next present on.
            "VICTORY_MENU_FRAMEGEN" => crate::streamline::set_framegen(value.parse().unwrap_or(0)),
            "VICTORY_FPS_LINE" => fps_line_on().store(value != "0", Ordering::Relaxed),
            "VICTORY_PANEL" => super::panel::shown().store(value == "1", Ordering::Relaxed),
            "VICTORY_ADVISOR" => super::panel::advisor_shown().store(value == "1", Ordering::Relaxed),
            _ => {}
        }
    }

    /// Writes the changed values over those in the settings file.
    fn save(&mut self) -> bool {
        let Some(path) = settings_file() else {
            self.note = localized(tr("NO FOLDER FOR THE SETTINGS FILE", "找不到设置文件目录")).to_owned();
            return false;
        };
        if let Some(dir) = path.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let mut kept: Vec<(String, String)> = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| l.split_once('=').map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())))
            .filter(|(k, _)| k.starts_with("VICTORY_"))
            .collect();
        for (i, item) in ITEMS.iter().enumerate() {
            if self.values[i] == self.started[i] {
                continue;
            }
            kept.retain(|(k, _)| k != item.var);
            kept.push((item.var.to_owned(), self.values[i].clone()));
        }
        let mut text = String::from("# Saved by the F1 menu; applied over the play settings at every start (an empty value: unset).\r\n");
        for (k, v) in &kept {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        match std::fs::write(&path, text) {
            Ok(()) => {
                tracing::info!(path = %path.display(), "settings menu: saved");
                self.started = self.values.clone();
                self.note = if std::env::var_os("VICTORY_MENU_FILE").is_some() {
                    localized(tr("SAVED. APPLIES AT THE NEXT START", "已保存。下次启动生效。"))
                } else {
                    // Started some other way (a script, another launcher): the file `victory play`
                    // reads at every start, which this start did not.
                    localized(tr("SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME", "已保存。VICTORY.EXE 启动游戏时生效。"))
                }
                .to_owned();
                true
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: not saved");
                self.note = localized(tr("COULD NOT SAVE THE SETTINGS FILE", "无法保存设置文件")).to_owned();
                false
            }
        }
    }

    /// Starts the launcher again in a new console, a few seconds on, and ends this run.
    /// `preload`: the launcher makes every shader first (`VICTORY_PRELOAD=1`, for that start alone).
    fn restart(&mut self, preload: bool) {
        self.restart_as(preload, false);
    }

    /// [`Menu::restart`]; `own_command`: without the launcher's line (a start of victory.exe by
    /// hand), with the command this process was started with (a save import, which must not
    /// leave the game running; the settings' restarts keep asking for the launcher).
    fn restart_as(&mut self, preload: bool, own_command: bool) {
        let quoted = |s: &std::ffi::OsStr| format!("'{}'", s.to_string_lossy().replace('\'', "''"));
        let (play, args) = match std::env::var_os("VICTORY_MENU_PLAY") {
            Some(play) => (play.to_string_lossy().replace('\'', "''"), get("VICTORY_MENU_ARGS")),
            None => {
                let Some(exe) = std::env::current_exe().ok().filter(|_| own_command) else {
                    self.note = localized(tr("SAVED. START THE LAUNCHER AGAIN YOURSELF", "已保存。请自行重新启动游戏。")).to_owned();
                    return;
                };
                let args: Vec<String> = std::env::args_os().skip(1).map(|a| quoted(&a)).collect();
                (exe.to_string_lossy().replace('\'', "''"), args.join(" "))
            }
        };
        // The preload is asked by VICTORY_PRELOAD=1, which both launchers read (victory.exe's is
        // `--preload`, the script's `-Preload`: the script's flag given to victory.exe was refused,
        // and the window closed before it could be read, 2026-11-27). A launcher that fails keeps
        // its window until Enter.
        let command = format!(
            "Start-Sleep 3; {}& '{play}' {args}; if ($LASTEXITCODE) {{ Read-Host 'The start failed (see above). Press Enter to close this window' }}",
            if preload { "$env:VICTORY_PRELOAD='1'; " } else { "" }
        );
        match new_console(&format!("powershell.exe -NoProfile -ExecutionPolicy Bypass -Command \"{}\"", command.replace('"', "\\\""))) {
            Ok(()) => {
                tracing::info!(command, preload, "settings menu: restarting");
                // Ended at once: std::process::exit runs the DLLs' unloading, which with
                // Streamline loaded did not come back (a windowless leftover process).
                // SAFETY: this process, with nothing of its own left to save.
                unsafe {
                    use windows_sys::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
                    TerminateProcess(GetCurrentProcess(), 0);
                }
                std::process::exit(0);
            }
            Err(e) => {
                tracing::warn!(error = %e, "settings menu: restart failed");
                self.note = localized(tr("SAVED, BUT THE RESTART FAILED", "已保存，但重启失败")).to_owned();
            }
        }
    }

    /// The warm-up start ([`warmup_seconds`]): once the game has drawn whole
    /// scenes for that long, this exe is marked as warmed up
    /// (`VICTORY_WARMUP_MARK`) and the game starts again. The time counts
    /// from the first frame of [`SCENE_DRAWS`] draws or more, not from the
    /// start: a player who waited on the title screen ("press A", about ten
    /// draws a frame) was restarted after 20 seconds and still had the 14 fps
    /// first run after it (2026-11-27).
    fn warmup(&mut self) {
        static BEGAN: OnceLock<std::time::Instant> = OnceLock::new();
        static DONE: AtomicBool = AtomicBool::new(false);
        static LAST: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let Some(seconds) = warmup_seconds() else { return };
        if DONE.load(Ordering::Relaxed) {
            return;
        }
        let ever = crate::list::draws_ever();
        let this_frame = ever.saturating_sub(LAST.swap(ever, Ordering::Relaxed));
        if BEGAN.get().is_none() && this_frame < SCENE_DRAWS {
            return;
        }
        if BEGAN.get_or_init(std::time::Instant::now).elapsed() < Duration::from_secs(seconds) {
            return;
        }
        DONE.store(true, Ordering::Relaxed);
        let mark = std::path::PathBuf::from(get("VICTORY_WARMUP_MARK"));
        let marked = mark.as_os_str().is_empty() || mark_written(&mark);
        if marked {
            tracing::info!(seconds, mark = %mark.display(), "first start of this victory.exe: warmed up; the game starts again");
            self.restart(false);
        } else {
            // The launcher arms a warm-up whenever no mark exists: one the
            // host could not write would have the game come back here for
            // ever, so this start goes on at its slow pace instead.
            tracing::warn!(mark = %mark.display(), "first start: the warmed mark could not be written; the game goes on, no restart");
            self.note = localized(tr("WARMED UP, BUT THE MARK WOULD NOT WRITE: THIS RUN GOES ON", "预热完成，但标记无法写入：本次将继续运行")).to_owned();
        }
    }

    /// Reads which saves `Saves` holds, keeping the one picked if it is still there.
    fn read_imports(&mut self) {
        let picked = self.imports.get(self.import_at).cloned();
        self.imports = crate::save_share::share().map(|s| crate::save_share::exports(&s)).unwrap_or_default();
        self.import_at = picked.and_then(|p| self.imports.iter().position(|n| *n == p)).unwrap_or(0);
    }

    /// Writes the game's save into a new zip in `Saves`.
    fn export_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = localized(tr("SAVE FOLDERS NOT KNOWN IN THIS START", "本次运行不知道存档目录")).to_owned();
            return;
        };
        let name = format!("save {}", crate::save_share::stamp());
        match crate::save_share::export(&data, &share, &name) {
            Ok(to) => {
                tracing::info!(to = %to.display(), "settings menu: save exported");
                self.note = format!("{}: {}.ZIP", localized(tr("EXPORTED TO SAVES", "已导出到 SAVES")), shown_name(&name));
                self.read_imports();
            }
            Err(e) => {
                tracing::warn!(error = %e, share = %share.display(), "settings menu: save not exported");
                self.note = if e.kind() == std::io::ErrorKind::NotFound {
                    localized(tr("NOTHING TO EXPORT: THE GAME HAS NOT SAVED YET", "没有可导出的存档：游戏尚未保存"))
                } else {
                    localized(tr("EXPORT FAILED: THE GAME FOLDER CANNOT BE WRITTEN", "导出失败：游戏目录不可写"))
                }
                .to_owned();
            }
        }
    }

    /// Stages the save picked to be put in place at the next start, and starts the game again.
    fn import_save(&mut self) {
        let (Some(data), Some(share)) = (crate::save_share::data(), crate::save_share::share()) else {
            self.note = localized(tr("SAVE FOLDERS NOT KNOWN IN THIS START", "本次运行不知道存档目录")).to_owned();
            return;
        };
        let Some(name) = self.imports.get(self.import_at).cloned() else {
            self.note = localized(tr("NO SAVE TO IMPORT: PUT ONE IN SAVES FIRST", "没有可导入的存档：请先放入 SAVES")).to_owned();
            return;
        };
        if let Err(e) = crate::save_share::stage(&data, &share, &name) {
            tracing::warn!(error = %e, name, "settings menu: save import not staged");
            self.note = if e.kind() == std::io::ErrorKind::NotFound {
                localized(tr("IMPORT FAILED: NO SAVE IN THAT ZIP", "导入失败：ZIP 中没有存档"))
            } else {
                localized(tr("IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE", "导入失败：ZIP 已损坏或不是存档"))
            }
            .to_owned();
            return;
        }
        tracing::info!(name, "settings menu: save import staged; put in place at the next start");
        // At once, before an autosave of this run (the staged save replaces the live one at
        // the start, so the import itself is safe either way). Back here only if it failed.
        self.note.clear();
        self.restart_as(false, true);
        if !self.note.is_empty() {
            self.note = localized(tr("IMPORTED, BUT THE RESTART FAILED: CLOSE THE GAME NOW", "已导入，但重启失败：请立即关闭游戏")).to_owned();
        }
    }

    /// Removes the settings file: the launcher's own settings at the next start.
    fn reset(&mut self) {
        if let Some(path) = settings_file() {
            let _ = std::fs::remove_file(path);
        }
        self.note = localized(tr("RESET. PLAY DEFAULTS AT THE NEXT START", "已重置。下次启动使用默认设置。")).to_owned();
    }

    /// Changes a setting and saves it at once: many players changed settings and closed the
    /// menu without the save lines, and lost them. The save lines stay (and restart, preload).
    fn change_and_save(&mut self, i: usize, step: isize) {
        self.change(i, step);
        if self.save() && live(&ITEMS[i]) {
            self.note = localized(tr("SAVED. ON NOW", "已保存。立即生效。")).to_owned();
        }
    }

    /// A frame was presented: the keys pressed since the last one.
    pub(super) fn frame(&mut self) {
        self.warmup();
        let pressed = std::mem::take(&mut *keys().lock().unwrap_or_else(|e| e.into_inner()));
        if pressed.is_empty() {
            self.hear_binding();
            return;
        }
        for vk in pressed {
            let open = Self::open();
            // Esc in the key bindings: a wait for a key ends, else back to the settings.
            if open && vk == VK_ESCAPE && let Some(b) = self.binds.as_mut() {
                if b.waiting.take().is_none() {
                    self.binds = None;
                }
                self.note.clear();
                self.changed = true;
                continue;
            }
            // Esc in the list of saves goes back to the settings.
            if open && self.picking && vk == VK_ESCAPE {
                self.picking = false;
                self.note.clear();
                self.changed = true;
                continue;
            }
            if vk == VK_F1 || (open && vk == VK_ESCAPE) {
                crate::SETTINGS_MENU_OPEN.store(!open && vk == VK_F1, Ordering::Relaxed);
                self.note.clear();
                self.picking = false;
                self.binds = None;
                if !open {
                    self.read_imports();
                }
                self.changed = true;
                continue;
            }
            if !open {
                continue;
            }
            // Only an Enter right after the first one starts a preload or an import.
            let confirmed = self.note == localized(CONFIRM_PRELOAD) || self.note == localized(CONFIRM_IMPORT);
            if confirmed {
                self.note.clear();
            }
            if self.picking {
                let (n, back) = (self.imports.len() + 1, self.import_at >= self.imports.len());
                match vk {
                    VK_UP => self.import_at = (self.import_at + n - 1) % n,
                    VK_DOWN => self.import_at = (self.import_at + 1) % n,
                    VK_RETURN if back => self.picking = false,
                    VK_RETURN if !confirmed => self.note = localized(CONFIRM_IMPORT).to_owned(),
                    VK_RETURN => self.import_save(),
                    _ => {}
                }
                self.changed = true;
                continue;
            }
            if let Some(b) = self.binds.as_mut() {
                let n = binds::ROWS.len() + 1;
                let sensitivity = binds::ROWS.get(b.at).is_some_and(|(name, _)| *name == binds::SENSITIVITY);
                if b.waiting.is_none() {
                    match vk {
                        VK_UP => b.at = (b.at + n - 1) % n,
                        VK_DOWN => b.at = (b.at + 1) % n,
                        VK_RETURN if b.at == binds::ROWS.len() => self.binds = None,
                        VK_LEFT | VK_RIGHT if sensitivity => {
                            self.note = match b.sensitivity(if vk == VK_LEFT { -1 } else { 1 }) {
                                Some(v) => format!("{}: {v}", localized(tr("MOUSE SENSITIVITY", "鼠标灵敏度"))),
                                None => localized(tr("COULD NOT SAVE BINDINGS.INI", "无法保存 BINDINGS.INI")).to_owned(),
                            };
                        }
                        VK_RETURN if !sensitivity => {
                            let label = binds::ROWS[b.at].1;
                            b.listen();
                            self.note = format!("{}: {}", localized(tr("PRESS A KEY OR MOUSE BUTTON", "请按一个键或鼠标键")), localized(label)).chars().take(COLUMNS as usize).collect();
                        }
                        _ => {}
                    }
                }
                self.changed = true;
                continue;
            }
            match vk {
                VK_UP => self.at = self.step(-1),
                VK_DOWN => self.at = self.step(1),
                VK_LEFT if self.at < ITEMS.len() => self.change_and_save(self.at, -1),
                VK_RIGHT if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN if ITEMS.get(self.at).is_some_and(|i| i.var == BINDS) => match binds::Binds::open() {
                    Some(b) => {
                        self.binds = Some(b);
                        self.note.clear();
                    }
                    None => localized(BINDS_OFF).clone_into(&mut self.note),
                },
                VK_RETURN if self.at < ITEMS.len() => self.change_and_save(self.at, 1),
                VK_RETURN => match self.at - ITEMS.len() {
                    0 => {
                        if self.save() {
                            self.restart(false);
                        }
                    }
                    1 => {
                        self.save();
                    }
                    PRELOAD if !confirmed => self.note = localized(CONFIRM_PRELOAD).to_owned(),
                    PRELOAD => {
                        if self.save() {
                            self.restart(true);
                        }
                    }
                    3 => self.reset(),
                    EXPORT => self.export_save(),
                    IMPORT => {
                        self.read_imports();
                        self.import_at = 0;
                        self.picking = true;
                    }
                    _ => crate::SETTINGS_MENU_OPEN.store(false, Ordering::Relaxed),
                },
                _ => {}
            }
            self.changed = true;
        }
        self.hear_binding();
    }

    /// Records the copy of the box onto `back` (in the copy-destination state).
    pub(super) fn draw(&mut self, host: &Host, list: &HostList, back: &ID3D12Resource, (width, height): (u32, u32), format: DXGI_FORMAT) {
        if self.failed {
            return;
        }
        // Closed: the frame-rate line in the top left corner, if it is wanted and there is a rate.
        let open = Self::open();
        let line = if open { None } else { fps_line() };
        if !open && line.is_none() {
            return;
        }
        // Our own copies are not part of a recorded frame (the recorder is in diagnostics builds).
        #[cfg(feature = "diagnostics")]
        let _ours = crate::replay::record::unrecorded();
        let scale = (height / 540).max(1);
        if self.buffers.as_ref().is_none_or(|b| (b.format, b.scale) != (format, scale)) {
            std::mem::forget(self.buffers.take());
            self.buffers = Buffers::new(host, format, scale);
            self.failed = self.buffers.is_none();
            self.changed = true;
        }
        if self.painted != line {
            self.painted = line.clone();
            self.changed = true;
        }
        let lines = if self.changed { Some(line.as_ref().map_or_else(|| self.lines(), |l| vec![l.clone()])) } else { None };
        let Some(buffers) = &mut self.buffers else { return };
        if let Some(lines) = lines {
            self.changed = false;
            buffers.write(&lines);
        }
        // The whole box in the middle, or of it the first line's part in the corner.
        let (w, h) = match &line {
            Some(l) => BOX.area(font::width(l), 1, chinese(), scale),
            None => size(scale),
        };
        let (w, h) = (w.min(width), h.min(height));
        let (x, y) = if line.is_some() { (0, 0) } else { ((width - w) / 2, (height - h) / 2) };
        let list = &list.list;
        // SAFETY: an open list and live resources; the box lies within both.
        unsafe {
            if std::mem::take(&mut buffers.fresh) {
                if std::mem::replace(&mut buffers.used, true) {
                    list.ResourceBarrier(&[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_SOURCE, D3D12_RESOURCE_STATE_COPY_DEST)]);
                }
                list.CopyResource(&buffers.card, &buffers.uploads[buffers.turn].0);
                list.ResourceBarrier(&[transition(&buffers.card, D3D12_RESOURCE_STATE_COPY_DEST, D3D12_RESOURCE_STATE_COPY_SOURCE)]);
            }
            let from = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(&buffers.card),
                Type: D3D12_TEXTURE_COPY_TYPE_PLACED_FOOTPRINT,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 {
                    PlacedFootprint: D3D12_PLACED_SUBRESOURCE_FOOTPRINT {
                        Offset: 0,
                        Footprint: D3D12_SUBRESOURCE_FOOTPRINT { Format: format, Width: size(scale).0, Height: size(scale).1, Depth: 1, RowPitch: buffers.pitch },
                    },
                },
            };
            let to = D3D12_TEXTURE_COPY_LOCATION {
                pResource: std::mem::transmute_copy(back),
                Type: D3D12_TEXTURE_COPY_TYPE_SUBRESOURCE_INDEX,
                Anonymous: D3D12_TEXTURE_COPY_LOCATION_0 { SubresourceIndex: 0 },
            };
            let part = D3D12_BOX { left: 0, top: 0, front: 0, right: w, bottom: h, back: 1 };
            list.CopyTextureRegion(&to, x, y, 0, &from, Some(&part));
        }
    }
}

/// The mouse and keyboard bindings (`bindings.ini`, F1's MOUSE AND KEYBOARD) as KEY BINDINGS
/// edits them: a line's keys replaced by the one pressed, written at once.
mod binds {
    use std::path::PathBuf;
    use std::sync::atomic::Ordering::Relaxed;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

    pub(super) const SENSITIVITY: &str = "Sensitivity";
    /// The name in the file, and on the line.
    pub(super) const ROWS: [(&str, super::Text); 21] = [
        ("MoveUp", super::tr("MOVE FORWARD", "前进")),
        ("MoveDown", super::tr("MOVE BACK", "后退")),
        ("MoveLeft", super::tr("MOVE LEFT", "左移")),
        ("MoveRight", super::tr("MOVE RIGHT", "右移")),
        ("RT", super::tr("RT (SHOOT, ACCELERATE)", "RT (射击/油门)")),
        ("LT", super::tr("LT (AIM, BRAKE)", "LT (瞄准/刹车)")),
        ("A", super::tr("A (CONFIRM)", "A (确认)")),
        ("B", super::tr("B (BACK)", "B (返回)")),
        ("X", super::tr("X", "X")),
        ("Y", super::tr("Y (CAR IN OR OUT)", "Y (上下车)")),
        ("LB", super::tr("LB", "LB")),
        ("RB", super::tr("RB", "RB")),
        ("LS", super::tr("LEFT STICK CLICK", "按下左摇杆")),
        ("RS", super::tr("RIGHT STICK CLICK", "按下右摇杆")),
        ("Menu", super::tr("MENU", "菜单键")),
        ("View", super::tr("VIEW", "视角键")),
        ("DpadUp", super::tr("D-PAD UP", "十字键 上")),
        ("DpadDown", super::tr("D-PAD DOWN", "十字键 下")),
        ("DpadLeft", super::tr("D-PAD LEFT", "十字键 左")),
        ("DpadRight", super::tr("D-PAD RIGHT", "十字键 右")),
        (SENSITIVITY, super::tr("MOUSE SENSITIVITY", "鼠标灵敏度")),
    ];

    pub(super) struct Binds {
        file: PathBuf,
        text: String,
        pub(super) at: usize,
        /// Waiting for a key: what was held when the wait began (it must be let go first).
        pub(super) waiting: Option<[bool; 256]>,
    }

    impl Binds {
        /// The file the game was started with (VICTORY_MNK_BINDINGS), if any.
        pub(super) fn open() -> Option<Binds> {
            let file = PathBuf::from(std::env::var_os("VICTORY_MNK_BINDINGS")?);
            let text = std::fs::read_to_string(&file).ok()?;
            Some(Binds { file, text, at: 0, waiting: None })
        }

        #[cfg(test)]
        pub(super) fn of(text: &str) -> Binds {
            Binds { file: PathBuf::new(), text: text.to_owned(), at: 0, waiting: None }
        }

        /// What the file sets `name` to, upper case ("" if nothing).
        pub(super) fn value(&self, name: &str) -> String {
            self.text.lines().find_map(|l| setting(l, name)).map(|v| v.trim().to_ascii_uppercase()).unwrap_or_default()
        }

        /// `name` set to `value` (its first line replaced, others of it dropped), written.
        pub(super) fn set(&mut self, name: &str, value: &str) -> bool {
            self.text = with(&self.text, name, value);
            let written = std::fs::write(&self.file, &self.text).is_ok();
            if written {
                crate::MNK_BINDINGS_CHANGED.fetch_add(1, Relaxed);
            }
            written
        }

        /// The sensitivity a step up or down (0.015 each), written; the new value.
        pub(super) fn sensitivity(&mut self, step: isize) -> Option<String> {
            let now = self.value(SENSITIVITY).parse::<f32>().ok().filter(|v| v.is_finite() && *v > 0.0).unwrap_or(0.135);
            let next = format!("{:.3}", (now + 0.015 * step as f32).clamp(0.015, 1.5));
            self.set(SENSITIVITY, &next).then_some(next)
        }

        pub(super) fn listen(&mut self) {
            self.waiting = Some(held());
        }

        /// While waiting: a key or mouse button pressed since (not Esc, which cancels, nor F1).
        pub(super) fn heard(&mut self) -> Option<u8> {
            let was = self.waiting.as_mut()?;
            let now = held();
            let key = (1..255).find(|&vk| now[vk] && !was[vk] && !matches!(vk, 0x1B | 0x70)).map(|vk| vk as u8);
            *was = now;
            if key.is_some() {
                self.waiting = None;
            }
            key
        }
    }

    fn held() -> [bool; 256] {
        let mut down = [false; 256];
        for (vk, d) in down.iter_mut().enumerate().skip(1).take(254) {
            // SAFETY: a plain query.
            *d = unsafe { GetAsyncKeyState(vk as i32) } < 0;
        }
        down
    }

    /// The value of a `name = value` line (case aside), comments cut.
    fn setting<'a>(line: &'a str, name: &str) -> Option<&'a str> {
        let (k, v) = line.split('#').next()?.split_once('=')?;
        k.trim().eq_ignore_ascii_case(name).then_some(v)
    }

    fn with(text: &str, name: &str, value: &str) -> String {
        let end = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let mut out: Vec<String> = Vec::new();
        let mut done = false;
        for line in text.lines() {
            if setting(line, name).is_some() {
                if !done {
                    out.push(format!("{name} = {value}"));
                    done = true;
                }
                continue;
            }
            out.push(line.to_owned());
        }
        if !done {
            out.push(format!("{name} = {value}"));
        }
        out.join(end) + end
    }

    /// A key as the bindings file names it (what the input module reads).
    pub(super) fn name(vk: u8) -> String {
        match vk {
            b'A'..=b'Z' | b'0'..=b'9' => (vk as char).to_string(),
            1 => "Mouse1".into(),
            2 => "Mouse2".into(),
            4 => "Mouse3".into(),
            5 => "Mouse4".into(),
            6 => "Mouse5".into(),
            8 => "Backspace".into(),
            9 => "Tab".into(),
            13 => "Enter".into(),
            16 => "Shift".into(),
            17 => "Ctrl".into(),
            18 => "Alt".into(),
            32 => "Space".into(),
            37 => "Left".into(),
            38 => "Up".into(),
            39 => "Right".into(),
            40 => "Down".into(),
            _ => format!("0x{vk:02X}"),
        }
    }

    #[cfg(test)]
    pub(super) fn edited(text: &str, name: &str, value: &str) -> String {
        with(text, name, value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set_chinese(on: bool) {
        CHINESE_HERE.with(|value| value.set(Some(on)));
    }

    fn strings<const N: usize>(values: [Text; N]) -> [String; N] {
        values.map(|value| localized(value).to_owned())
    }

    fn fits(line: &str) -> bool {
        font::width(line) <= COLUMNS * font::ASCII_WIDTH
    }

    fn has_picture(line: &str) -> bool {
        line.chars().all(|c| !c.is_ascii() || glyph(c.to_ascii_uppercase() as u8) != glyph(b'#'))
    }

    /// A mark that lands ends the warm-up; one that cannot (here, beside a
    /// file of the same name) does not: the launcher arms a new warm-up
    /// whenever no mark exists, and a restart without one would come back
    /// here for ever.
    #[test]
    fn a_mark_that_cannot_be_written_does_not_end_the_warm_up() {
        let dir = tempfile::tempdir().unwrap();
        let blocked = dir.path().join("a file");
        std::fs::write(&blocked, b"not a folder").unwrap();
        assert!(mark_written(&dir.path().join("warmed").join("mark")));
        assert!(!mark_written(&blocked.join("mark")));
    }

    #[test]
    fn a_change_is_saved_at_once_however_the_game_was_started() {
        set_chinese(false);
        let home = std::env::temp_dir().join(format!("victory-menu-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        // SAFETY: no other test in this crate reads these two.
        unsafe {
            std::env::remove_var("VICTORY_MENU_FILE");
            std::env::set_var("VICTORY_HOME", &home);
        }
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        menu.started = menu.values.clone();
        let dlss = ITEMS.iter().position(|i| i.var == "VICTORY_MENU_DLSS").expect("in the menu");
        menu.change_and_save(dlss, 1);
        let text = std::fs::read_to_string(home.join("victory-settings.txt")).expect("saved without a save line");
        assert!(text.contains("VICTORY_MENU_DLSS=quality"), "{text}");
        assert_eq!(menu.note, "SAVED. APPLIES WHEN VICTORY.EXE STARTS THE GAME");
        // Every note fits the box and has its letters.
        for note in [menu.note.as_str(), "SAVED. ON NOW", "SAVED. APPLIES AT THE NEXT START", "NO FOLDER FOR THE SETTINGS FILE"] {
            assert!(fits(note), "{note}");
            assert!(has_picture(note), "{note}");
        }
        let _ = std::fs::remove_dir_all(&home);
    }

    #[test]
    fn every_line_fits_and_every_character_has_a_picture() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        menu.started = menu.values.clone();
        for chinese in [false, true] {
            set_chinese(chinese);
            for at in 0..ITEMS.len() + ACTIONS.len() {
                menu.at = at;
                for line in menu.lines() {
                    assert!(fits(&line), "{line}");
                    assert!(has_picture(&line), "{line}");
                }
            }
        }
    }

    #[test]
    fn the_link_is_always_right_under_the_note() {
        set_chinese(false);
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        menu.started = menu.values.clone();
        for note in ["", "SAVED"] {
            menu.note = note.to_owned();
            for at in 0..ITEMS.len() + ACTIONS.len() {
                menu.at = at;
                let lines = menu.lines();
                assert_eq!(lines.len(), LINES as usize);
                let n = lines.len();
                assert!(lines[n - 2].starts_with("* = CHANGED") || lines[n - 2] == note, "{}", lines[n - 2]);
                assert_eq!(lines[n - 1], REPO);
                // What a preload costs, and what MFG Unlocker is, is said while it is picked, and only then.
                let about = &lines[n - 5..n - 2];
                if at == ITEMS.len() + PRELOAD {
                    assert_eq!(about, strings(ABOUT_PRELOAD).as_slice());
                } else if at == ITEMS.len() + EXPORT {
                    assert_eq!(about, strings(ABOUT_EXPORT).as_slice());
                } else if at == ITEMS.len() + IMPORT {
                    assert_eq!(about, strings(ABOUT_IMPORT).as_slice());
                } else if at < ITEMS.len() && ITEMS[at].var == MFG {
                    assert_eq!(about, strings(ABOUT_MFG).as_slice());
                } else if at < ITEMS.len() && ITEMS[at].var == S_RES {
                    assert_eq!(about, strings(ABOUT_S_RES).as_slice());
                } else {
                    assert!(about.iter().all(String::is_empty), "{about:?}");
                }
            }
        }
        assert_eq!(localized(ACTIONS[PRELOAD]), "PRELOAD SHADERS (RESTARTS THE GAME)");
        assert!(fits(localized(CONFIRM_PRELOAD)));
        assert_eq!(localized(ACTIONS[EXPORT]), "EXPORT SAVE (TO SAVES IN THE GAME FOLDER)");
        assert_eq!(localized(ACTIONS[IMPORT]), "IMPORT SAVE (PICK FROM SAVES)");
        let pick = [localized(PICK_TITLE), localized(PICK_HELP), localized(PICK_NONE), localized(PICK_BACK), localized(CONFIRM_IMPORT), "IMPORT FAILED: THAT ZIP IS DAMAGED OR NOT A SAVE"];
        let mut checked = strings(ABOUT_EXPORT).to_vec();
        checked.extend(strings(ABOUT_IMPORT));
        checked.extend(strings(ABOUT_PICK));
        checked.extend(pick.iter().map(|line| (*line).to_owned()));
        for line in checked {
            assert!(fits(&line), "{line}");
            assert!(has_picture(&line), "{line}");
        }
        assert!(strings(ABOUT_MFG).iter().all(|l| fits(l)));
        for line in strings(ABOUT_NO_DLSS) {
            assert!(fits(&line) && has_picture(&line), "{line}");
        }
        // DLSS picked on where NVIDIA's files are missing (no VICTORY_STREAMLINE_DIR in tests): said so.
        let dlss = ITEMS.iter().position(|i| i.var == DLSS).expect("in the menu");
        menu.at = dlss;
        menu.values[dlss] = "quality".to_owned();
        let lines = menu.lines();
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], strings(ABOUT_NO_DLSS).as_slice());
        menu.values[dlss] = "off".to_owned();
        let lines = menu.lines();
        assert!(lines[lines.len() - 5..lines.len() - 2].iter().all(String::is_empty));
        assert_eq!(ITEMS.iter().filter(|i| i.var == MFG).count(), 1);
        // Frame generation turned on in a run started without it (no Streamline in tests): a
        // restart is required, and the menu says so; OFF needs no word.
        for line in strings(ABOUT_FRAMEGEN_RESTART) {
            assert!(fits(&line) && has_picture(&line), "{line}");
        }
        let fg = ITEMS.iter().position(|i| i.var == FRAMEGEN).expect("in the menu");
        menu.at = fg;
        menu.values[fg] = "0".to_owned();
        menu.change(fg, 1);
        assert_eq!(menu.values[fg], "2");
        assert_eq!(menu.note, "RESTART REQUIRED TO ENABLE FRAME GENERATION");
        let lines = menu.lines();
        assert_eq!(&lines[lines.len() - 5..lines.len() - 2], strings(ABOUT_FRAMEGEN_RESTART).as_slice());
        menu.change(fg, -1);
        assert!(menu.note.is_empty());
        let lines = menu.lines();
        assert!(lines[lines.len() - 5..lines.len() - 2].iter().all(String::is_empty));
    }

    #[test]
    fn the_picture_line_is_the_consoles() {
        set_chinese(true);
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        menu.started = menu.values.clone();
        let at = |var: &str| ITEMS.iter().position(|i| i.var == var).expect("in the menu");
        let (console, x, s, dlss) = (at(CONSOLE), at(X_RES), at(S_RES), at(DLSS));
        let shown = |menu: &Menu, label: &str| menu.lines().iter().any(|l| l.contains(label));
        "series-x".clone_into(&mut menu.values[console]);
        assert!(shown(&menu, "X 机型画面") && !shown(&menu, "S 机型画面"));
        // down from the console: the Series X line, never the hidden one
        menu.at = console;
        assert_eq!(menu.step(1), x);
        assert!(!menu.rows().contains(&s));
        "series-s".clone_into(&mut menu.values[console]);
        assert!(shown(&menu, "S 机型画面") && !shown(&menu, "X 机型画面"));
        assert_eq!(menu.step(1), s);
        assert_eq!(menu.step(-1), console - 1);
        // the size and DLSS's mode follow each other on Series S
        "quality".clone_into(&mut menu.values[dlss]);
        "720".clone_into(&mut menu.values[s]);
        menu.change(s, 1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("626", "balanced"));
        menu.change(s, 1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("540", "performance"));
        menu.change(dlss, -2);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "quality"));
        // DLSS off is 720, and 720 leaves it off; another size turns DLSS on at its mode
        menu.change(dlss, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "off"));
        menu.change(s, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("1080", "dlaa"));
        "off".clone_into(&mut menu.values[dlss]);
        "626".clone_into(&mut menu.values[s]);
        menu.change(s, -1);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("720", "off"));
        menu.change(s, 2);
        assert_eq!((menu.values[s].as_str(), menu.values[dlss].as_str()), ("540", "performance"));
        menu.at = s;
        assert_eq!(&menu.lines()[menu.lines().len() - 5..menu.lines().len() - 2], strings(ABOUT_S_RES).as_slice());
        for line in strings(ABOUT_S_RES) {
            assert!(fits(&line), "{line}");
            assert!(line.chars().all(|c| !c.is_ascii() || c == '#' || glyph(c.to_ascii_uppercase() as u8) != glyph(b'#')), "{line}");
        }
    }

    #[test]
    fn key_bindings_are_shown_and_written() {
        set_chinese(false);
        let text = "# keys\r\nSensitivity = 0.135\r\nRT = Mouse1\r\nY = F # car\r\nY = G\r\n";
        let edited = binds::edited(text, "Y", "E");
        assert_eq!(edited, "# keys\r\nSensitivity = 0.135\r\nRT = Mouse1\r\nY = E\r\n");
        assert!(binds::edited("A = Shift\n", "LB", "Tab").ends_with("LB = Tab\n"));
        let b = binds::Binds::of(&edited);
        assert_eq!((b.value("rt").as_str(), b.value("Y").as_str(), b.value("LB").as_str()), ("MOUSE1", "E", ""));
        assert_eq!((binds::name(b'W'), binds::name(1), binds::name(0xA2)), ("W".to_owned(), "Mouse1".to_owned(), "0xA2".to_owned()));
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: Some(b) };
        menu.started = menu.values.clone();
        let mut fixed = vec![
            localized(BINDS_TITLE).to_owned(),
            localized(BINDS_HELP).to_owned(),
            localized(BINDS_BACK).to_owned(),
            localized(BINDS_OFF).to_owned(),
            "COULD NOT SAVE BINDINGS.INI".to_owned(),
            "MOUSE SENSITIVITY: 0.150".to_owned(),
        ];
        fixed.extend(binds::ROWS.iter().map(|(_, l)| format!("PRESS A KEY OR MOUSE BUTTON: {}", localized(*l))));
        for at in 0..=binds::ROWS.len() {
            menu.binds.as_mut().expect("shown").at = at;
            let lines = menu.lines();
            assert_eq!(lines.len(), 3 + ROWS + 1 + 3 + 2);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], strings(ABOUT_BINDS).as_slice());
            assert!(lines.iter().any(|l| l.starts_with('>')));
            fixed.extend(lines);
        }
        for line in fixed.iter().map(String::as_str).chain(strings(ABOUT_BINDS).iter().map(String::as_str)) {
            assert!(fits(&line), "{line}");
            assert!(has_picture(&line), "{line}");
        }
    }

    #[test]
    fn language_choice_respects_explicit_english_and_font_support() {
        assert!(chinese_for(true, None));
        assert!(chinese_for(true, Some("auto")));
        assert!(chinese_for(true, Some("zh")));
        assert!(!chinese_for(true, Some("en")));
        assert!(!chinese_for(false, None));
        assert!(!chinese_for(false, Some("zh")));

        let language = ITEMS.iter().find(|item| item.var == LANGUAGE).expect("language setting");
        assert_eq!(language.values.iter().map(|value| value.0).collect::<Vec<_>>(), ["auto", "en", "zh"]);
        assert!(ITEMS.iter().any(|item| item.var == "VICTORY_IME_ENGLISH"));
    }

    #[test]
    fn frame_generation_label_falls_back_to_english_without_chinese_rendering() {
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        menu.started = menu.values.clone();
        menu.at = ITEMS.iter().position(|item| item.var == FRAMEGEN).expect("frame generation setting");

        set_chinese(true);
        assert!(menu.lines().iter().any(|line| line.contains("帧生成")));
        set_chinese(false);
        let lines = menu.lines();
        assert!(lines.iter().any(|line| line.contains("FRAME GENERATION")));
        assert!(!lines.iter().any(|line| line.contains("帧生成")));
    }

    #[test]
    fn values_cycle_both_ways() {
        let mut menu = Menu { values: ITEMS.iter().map(|i| i.values[0].0.to_owned()).collect(), started: Vec::new(), at: 0, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: Vec::new(), import_at: 0, picking: false, binds: None };
        menu.started = menu.values.clone();
        let n = ITEMS[0].values.len();
        for _ in 0..n {
            menu.change(0, 1);
        }
        assert_eq!(menu.values[0], ITEMS[0].values[0].0);
        menu.change(0, -1);
        assert_eq!(menu.values[0], ITEMS[0].values[n - 1].0);
    }

    #[test]
    fn a_shared_save_name_is_shown_in_letters_the_menu_has() {
        set_chinese(false);
        let names = vec!["save 2026-11-27 23-45-10.zip".to_owned(), "Jason's boat ~ 100% [\u{e9}] and a very long name that goes on and on.zip".to_owned()];
        let mut menu = Menu { values: ITEMS.iter().map(|_| String::new()).collect(), started: Vec::new(), at: ITEMS.len() + IMPORT, note: String::new(), changed: false, painted: None, buffers: None, failed: false, imports: names, import_at: 0, picking: true, binds: None };
        menu.started = menu.values.clone();
        let check = |menu: &Menu| {
            let lines = menu.lines();
            assert_eq!(lines.len(), LINES as usize);
            assert_eq!(lines[lines.len() - 1], REPO);
            assert_eq!(&lines[lines.len() - 5..lines.len() - 2], strings(ABOUT_PICK).as_slice());
            for line in &lines {
                assert!(fits(&line), "{line}");
                assert!(has_picture(&line), "{line}");
            }
            lines
        };
        let lines = check(&menu);
        assert!(lines.iter().any(|l| l == "> SAVE 2026-11-27 23-45-10.ZIP"), "{lines:?}");
        assert!(lines.iter().any(|l| l == &format!("  {}", localized(PICK_BACK))), "{lines:?}");
        menu.import_at = 1;
        check(&menu);
        menu.import_at = 2;
        assert!(check(&menu).iter().any(|l| l == &format!("> {}", localized(PICK_BACK))));
        // Many saves: the list scrolls and the box keeps its size.
        menu.imports = (0..50).map(|i| format!("save {i}.zip")).collect();
        for at in [0, 25, 49, 50] {
            menu.import_at = at;
            let lines = check(&menu);
            let picked = if at == 50 { format!("> {}", localized(PICK_BACK)) } else { format!("> SAVE {at}.ZIP") };
            assert!(lines.contains(&picked), "{at}: {lines:?}");
        }
        menu.imports.clear();
        menu.import_at = 0;
        let lines = check(&menu);
        assert!(lines.iter().any(|l| l == localized(PICK_NONE)));
        assert!(lines.iter().any(|l| l == &format!("> {}", localized(PICK_BACK))));
    }
}
