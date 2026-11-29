//! The game's own settings (F1, GAME SETTINGS): its picture, video and sound options, which it
//! keeps in `<data>\<title id>\storage\settings\settings.xml`, read and written here.
//!
//! What that file is (read from the files of two data folders on 2026-11-29, one started as
//! Series X, one as Series S): XML, root `rage__fwSystemSettingsCollection`, groups
//! `graphics`, `advancedGraphics`, `video`, `ai`, `audio`, `population`, `physics`, each value
//! one empty element `<name value="..." />` (two nested ones, `uiResolution` and
//! `resolutionFullscreen`, hold `width`/`height`). Values are `true`/`false`, whole numbers,
//! or decimals with a point and exactly six places (`%f`: `1.000000`, `-1.500000`). CRLF line
//! ends. No checksum or signature was found in or beside it. The game writes the whole file
//! again when its own settings are saved, so a value written here lasts until then, unless
//! PERSISTENT is on: then [`start`] writes the kept values again at every start.
//!
//! Only the bytes of a value change: [`Doc`] keeps the text as read and splices a new value
//! between the quotes, so the rest of the file (spacing, order, line ends, elements we do not
//! know) stays byte for byte. A write goes to a file beside it first and is renamed over it
//! (on Windows, `MoveFileExW` with `MOVEFILE_REPLACE_EXISTING`), and the first write keeps the
//! file as it was in `settings.xml.victory-backup`.
//!
//! Left out of the menu on purpose:
//! - What the launcher sets itself, so a value there would do nothing or fight it
//!   (`apps/victory/src/native_1440p.rs`): `video/uiOverlay`, `video/uiResolution/*`,
//!   `video/resolutionFullscreen/*` (written into the title's settings each time they are
//!   stored), `graphics/fsrQuality` (with DLSS or the 1440p output the launcher picks the
//!   title's upscaler mode itself; the title's FidelityFX path from 540 stopped Series S at the
//!   start, `S_MODES` in `host/menu.rs`), and `videoCardDescription` (text, not a value).
//! - Bookkeeping, not choices: `versionMajor`/`versionMinor`, `hdrPeakBrightness*DefaultNits`,
//!   `hdrPeakBrightnessManuallyChanged`.
//! - What the host decides here, or what nobody has seen change anything: `video/adapterIndex`,
//!   `video/outputIndex`, `video/refreshRate/*`, `video/tripleBuffered`, `video/vSync` (our
//!   swap chain presents, `SWAP CHAIN BUFFERS` and `GPU` in F1), `graphics/graphicsQualityPreset`
//!   (`0.000000` in both files, its meaning unknown).
//!
//! The binary `SettingsProfileSettings` save container (controls, sound levels) is never
//! touched: it holds a check value nobody has worked out (`save_share.rs`, `SETTINGS`).
//!
//! shortcut: the ranges ([`SPECS`]) come from the two files' values and from what each name
//! says, not from the title's code: each range holds both values seen and stays close to them.
//! Where the meaning is unclear the help says "assumed"; widening one needs a test run.

use std::io;
use std::path::{Path, PathBuf};

/// The file, from `<data>\<title id>`.
pub const XML: [&str; 3] = ["storage", "settings", "settings.xml"];
/// What the first write keeps, beside the file.
pub const BACKUP: &str = "settings.xml.victory-backup";
/// The kept values (PERSISTENT), beside the F1 menu's `victory-settings.txt`.
pub const KEPT: &str = "victory-game-settings.txt";
const ROOT: &str = "rage__fwSystemSettingsCollection";

/// `settings.xml` of the data folder `data` (`<data>\<title id>`).
pub fn xml_path(data: &Path) -> PathBuf {
    XML.iter().fold(data.to_path_buf(), |p, part| p.join(part))
}

/// The F1 menu's settings file: the one `VICTORY_MENU_FILE` names (`victory play` and
/// `play-foxhound.ps1` set it); else `victory-settings.txt` in `VICTORY_HOME` or
/// `%LOCALAPPDATA%\victory`, the one `victory play` reads at every start.
pub fn menu_file() -> Option<PathBuf> {
    let set = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
    set("VICTORY_MENU_FILE")
        .or_else(|| set("VICTORY_HOME").map(|home| home.join("victory-settings.txt")))
        .or_else(|| set("LOCALAPPDATA").map(|base| base.join("victory").join("victory-settings.txt")))
}

/// [`KEPT`] beside [`menu_file`].
pub fn kept_file() -> Option<PathBuf> {
    menu_file().map(|f| f.with_file_name(KEPT))
}

/// What a value is, and for a number its range and the slider's step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    Bool,
    Int { min: i64, max: i64, step: i64 },
    Float { min: f64, max: f64, step: f64 },
}

impl Kind {
    /// The range as numbers (a switch: none).
    pub fn range(self) -> Option<(f64, f64)> {
        match self {
            Kind::Bool => None,
            Kind::Int { min, max, .. } => Some((min as f64, max as f64)),
            Kind::Float { min, max, .. } => Some((min, max)),
        }
    }

    /// Whether a value of it may be below zero (a minus may be typed).
    pub fn negative(self) -> bool {
        self.range().is_some_and(|(min, _)| min < 0.0)
    }
}

/// An option the menu offers: its path in the file (groups and name, `/` between), its line in
/// the menu, its kind, and what it does in German and in English (the F1 help).
pub struct Spec {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    pub help: [&'static str; 2],
}

const fn int(min: i64, max: i64, step: i64) -> Kind {
    Kind::Int { min, max, step }
}
const fn float(min: f64, max: f64, step: f64) -> Kind {
    Kind::Float { min, max, step }
}

const TEX_HELP: [&str; 2] = [
    "Textur-Detailstufe dieser Gruppe. Welche Richtung schärfer ist, ist nicht gemessen: klein probieren.",
    "Texture detail step of this group. Which way is sharper is not measured: try small steps.",
];
const FPS_HELP: [&str; 2] = [
    "Bildrate, die das Spiel anstrebt. Der Launcher gibt ihm seine eigene (FRAME RATE CAP), dann wohl wirkungslos.",
    "Frame rate the game aims for. The launcher gives it its own (FRAME RATE CAP): then this likely does nothing.",
];

/// Every option the menu offers, in its order. The ranges: see the module's note.
#[rustfmt::skip]
pub const SPECS: &[Spec] = &[
    // Seen: false in both files. The host's swap chain is SDR.
    Spec { key: "graphics/hdr", label: "HDR", kind: Kind::Bool, help: [
        "HDR-Bild des Spiels. Dieser Fork zeigt SDR: AN ist ungetestet und kann die Farben verfälschen.",
        "The game's HDR picture. This fork shows SDR: ON is untested and may distort the colours."] },
    // Seen: 50. The console's sliders run 0 to 100 (assumed).
    Spec { key: "graphics/hdrIntensity", label: "HDR INTENSITY", kind: int(0, 100, 5), help: [
        "Stärke des HDR-Effekts. Wirkt nur mit HDR an.",
        "Strength of the HDR effect. Only with HDR on."] },
    // Seen: 1000 (the game's default for the game, 600 for its menus).
    Spec { key: "graphics/hdrPeakBrightness", label: "HDR PEAK NITS", kind: int(400, 2000, 50), help: [
        "Hellste Stufe des HDR-Bildes in Nits, passend zum Bildschirm. Nur mit HDR an.",
        "Brightest level of the HDR picture in nits, to match the screen. Only with HDR on."] },
    // Seen: 50.
    Spec { key: "graphics/hdrBlackLevels", label: "HDR BLACK LEVEL", kind: int(0, 100, 5), help: [
        "Wie dunkel Schwarz im HDR-Bild ist. Nur mit HDR an.",
        "How dark black is in the HDR picture. Only with HDR on."] },
    Spec { key: "graphics/hdrFilmicMode", label: "HDR FILMIC MODE", kind: Kind::Bool, help: [
        "Filmischer Bildlook für HDR. Nur mit HDR an.",
        "A filmic look for HDR. Only with HDR on."] },
    // Seen: 15 and 20.
    Spec { key: "graphics/gamma", label: "GAMMA (BRIGHTNESS)", kind: int(0, 30, 1), help: [
        "Helligkeit des Bildes, wie im Spielmenü. Höher ist heller. Bereich angenommen.",
        "Brightness of the picture, as in the game's menu. Higher is brighter. Range assumed."] },
    // Seen: 0. Off, 2x, 4x, 8x, 16x assumed.
    Spec { key: "graphics/anisotropicFiltering", label: "ANISOTROPIC FILTERING", kind: int(0, 4, 1), help: [
        "Schärfere Texturen, die schräg gesehen werden. Höher kostet etwas Grafikzeit. Stufen 0-4 angenommen.",
        "Sharper textures seen at an angle. Higher costs some GPU time. Steps 0-4 assumed."] },
    // Seen: 30.
    Spec { key: "graphics/desiredFPS", label: "DESIRED FPS (GAME)", kind: int(30, 120, 30), help: FPS_HELP },
    Spec { key: "advancedGraphics/asyncComputeEnabled", label: "ASYNC COMPUTE", kind: Kind::Bool, help: [
        "Lässt Grafikarbeit nebeneinander laufen, wie auf der Konsole. AUS nur zum Testen bei Bildfehlern.",
        "Lets graphics work run side by side, as on the console. OFF only to test picture faults."] },
    Spec { key: "advancedGraphics/damageModelsEnabled", label: "DAMAGE MODELS", kind: Kind::Bool, help: [
        "Sichtbare Schäden an Fahrzeugen und Dingen. AUS spart etwas Arbeit und sieht schlichter aus.",
        "Visible damage on vehicles and things. OFF saves some work and looks plainer."] },
    // Seen: 0 (Series X) and 1 (Series S).
    Spec { key: "advancedGraphics/decorationResolutionShift", label: "DECORATION RES SHIFT", kind: int(0, 2, 1), help: [
        "Verkleinert Deko-Details (Series X 0, Series S 1). Höher ist gröber und spart Arbeit. Bereich angenommen.",
        "Shrinks decoration detail (Series X 0, Series S 1). Higher is coarser, saves work. Range assumed."] },
    // Seen: 0 in both.
    Spec { key: "advancedGraphics/directionalScreenSpaceShadowQuality", label: "SCREEN SPACE SHADOWS", kind: float(0.0, 1.0, 0.25), help: [
        "Feine Sonnenschatten aus dem Bild. Gesehen: 0. Höher kostet Grafikzeit. Bereich angenommen.",
        "Fine sun shadows made from the picture. Seen at 0. Higher costs GPU time. Range assumed."] },
    // Seen: 0.2. FidelityFX's sharpness runs 0 to 1.
    Spec { key: "advancedGraphics/fsrSharpen", label: "FSR SHARPEN", kind: float(0.0, 1.0, 0.05), help: [
        "Nachschärfen beim FSR-Hochskalieren des Spiels. Mit DLSS vermutlich ohne Wirkung.",
        "Sharpening of the game's FSR upscaling. Likely no effect with DLSS."] },
    // Seen: 1.0 (Series X) and 0.8 (Series S).
    Spec { key: "advancedGraphics/grassLod", label: "GRASS DETAIL", kind: float(0.5, 1.5, 0.1), help: [
        "Wie weit und dicht Gras gezeichnet wird (Series X 1.0, Series S 0.8). Mehr kostet Grafikzeit.",
        "How far and dense grass is drawn (Series X 1.0, Series S 0.8). More costs GPU time."] },
    // Seen: 1.0.
    Spec { key: "advancedGraphics/lodScale", label: "LOD SCALE (DETAIL RANGE)", kind: float(0.5, 1.5, 0.1), help: [
        "Ab welcher Entfernung Dinge vereinfacht werden. Höher zeigt mehr Detail, kostet CPU, GPU und Speicher.",
        "Distance at which things get simpler. Higher shows more detail, costs CPU, GPU and memory."] },
    // Seen: as each label's note; each range is half to twice that, the step a quarter of it.
    Spec { key: "advancedGraphics/texLodScale_Global", label: "TEX LOD GLOBAL", kind: float(0.5, 2.0, 0.25), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_Mat_High", label: "TEX LOD MATERIAL HIGH", kind: float(0.125, 0.5, 0.0625), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_Mat_Med", label: "TEX LOD MATERIAL MEDIUM", kind: float(0.25, 1.0, 0.125), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_Mat_Low", label: "TEX LOD MATERIAL LOW", kind: float(0.5, 2.0, 0.25), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_Buildings", label: "TEX LOD BUILDINGS", kind: float(0.5, 2.0, 0.25), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_Objects", label: "TEX LOD OBJECTS", kind: float(0.5, 2.0, 0.25), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_HD", label: "TEX LOD HD", kind: float(0.5, 2.0, 0.25), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_OrphanHD", label: "TEX LOD ORPHAN HD", kind: float(0.5, 2.0, 0.25), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_LOD", label: "TEX LOD LOD", kind: float(1.0, 4.0, 0.5), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_SLOD1", label: "TEX LOD SLOD1", kind: float(2.0, 8.0, 1.0), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_SLOD2", label: "TEX LOD SLOD2", kind: float(4.0, 16.0, 2.0), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_SLOD3", label: "TEX LOD SLOD3", kind: float(8.0, 32.0, 4.0), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_SLOD4", label: "TEX LOD SLOD4", kind: float(16.0, 64.0, 8.0), help: TEX_HELP },
    // Seen: 1.0.
    Spec { key: "advancedGraphics/smallCullThreshold", label: "SMALL OBJECT CULLING", kind: float(0.5, 2.0, 0.1), help: [
        "Ab welcher Größe kleine Dinge weggelassen werden. Welche Richtung mehr weglässt, ist nicht gemessen.",
        "Size below which small things are left out. Which way leaves out more is not measured."] },
    // Seen: 5.
    Spec { key: "advancedGraphics/maxTexUpgradesPerFrame", label: "TEXTURE UPGRADES/FRAME", kind: int(1, 20, 1), help: [
        "Wie viele Texturen je Bild schärfer nachgeladen werden. Mehr: früher scharf, mehr Arbeit je Bild.",
        "Textures sharpened each frame. More: sharp sooner, more work each frame."] },
    // Seen: 2.
    Spec { key: "advancedGraphics/lensFlaresScreenResDivExponent", label: "LENS FLARE RES DIVIDER", kind: int(0, 4, 1), help: [
        "Auflösung der Linsenreflexe, geteilt durch 2 hoch diesen Wert. Höher ist gröber, spart Arbeit.",
        "Lens flare resolution, divided by 2 to this power. Higher is coarser, saves work."] },
    Spec { key: "advancedGraphics/motionBlur", label: "MOTION BLUR", kind: Kind::Bool, help: [
        "Bewegungsunschärfe bei schnellen Bewegungen. Geschmackssache: AUS wirkt schärfer.",
        "Blur on fast motion. A matter of taste: OFF looks sharper."] },
    // Seen: 16.
    Spec { key: "advancedGraphics/motionBlurLimit", label: "MOTION BLUR LIMIT", kind: float(0.0, 32.0, 1.0), help: [
        "Längste Spur der Bewegungsunschärfe. Kleiner ist dezenter. Einheit unbekannt, gesehen: 16.",
        "Longest motion blur streak. Lower is subtler. Unit unknown, seen at 16."] },
    // Seen: 1.0.
    Spec { key: "advancedGraphics/motionBlurScale", label: "MOTION BLUR STRENGTH", kind: float(0.0, 1.5, 0.1), help: [
        "Stärke der Bewegungsunschärfe. Kleiner ist schwächer, gesehen: 1.0.",
        "Motion blur strength. Lower is weaker, seen at 1.0."] },
    Spec { key: "advancedGraphics/rtLODLightShadows", label: "RT SHADOWS FAR LIGHTS", kind: Kind::Bool, help: [
        "Raytracing-Schatten ferner Lichter. Wirkt vermutlich nur mit RAY TRACING an (F1). Kostet Grafikzeit.",
        "Ray-traced shadows of far lights. Likely only with RAY TRACING on (F1). Costs GPU time."] },
    Spec { key: "advancedGraphics/rtDynamicShadows", label: "RT DYNAMIC SHADOWS", kind: Kind::Bool, help: [
        "Raytracing-Schatten bewegter Dinge. Wirkt vermutlich nur mit RAY TRACING an (F1). Kostet Grafikzeit.",
        "Ray-traced shadows of moving things. Likely only with RAY TRACING on (F1). Costs GPU time."] },
    // Seen: true (Series X) and false (Series S).
    Spec { key: "advancedGraphics/shadowAlphaTintedShadows", label: "TINTED SHADOWS", kind: Kind::Bool, help: [
        "Gefärbte Schatten durchscheinender Flächen (Series X an, Series S aus). AUS spart etwas Arbeit.",
        "Tinted shadows of see-through surfaces (Series X on, Series S off). OFF saves some work."] },
    // Seen: false.
    Spec { key: "advancedGraphics/shadowLongShadows", label: "LONG SHADOWS", kind: Kind::Bool, help: [
        "Längere Schatten bei tiefer Sonne. AN ist ungetestet und kostet vermutlich Grafikzeit.",
        "Longer shadows with a low sun. ON is untested and likely costs GPU time."] },
    Spec { key: "advancedGraphics/shadowParticleShadows", label: "PARTICLE SHADOWS", kind: Kind::Bool, help: [
        "Schatten von Rauch und Partikeln. AUS spart etwas Arbeit.",
        "Shadows of smoke and particles. OFF saves some work."] },
    Spec { key: "advancedGraphics/sharpenEnabled", label: "SHARPEN", kind: Kind::Bool, help: [
        "Das Spiel schärft das fertige Bild nach.",
        "The game sharpens the finished picture."] },
    // Seen: 1.0.
    Spec { key: "advancedGraphics/sharpenIntensity", label: "SHARPEN STRENGTH", kind: float(0.0, 1.5, 0.1), help: [
        "Stärke des Nachschärfens. Zu hoch gibt helle Kanten. Nur mit SHARPEN an.",
        "Sharpening strength. Too high gives bright edges. Only with SHARPEN on."] },
    // Seen: 2.
    Spec { key: "advancedGraphics/ssroSampleCount", label: "SSRO SAMPLES", kind: int(1, 4, 1), help: [
        "Proben für Bildschirm-Spiegelung und -Schatten. Mehr: ruhiger, kostet Grafikzeit. Bereich angenommen.",
        "Samples for screen-space reflection and shade. More: steadier, costs GPU time. Range assumed."] },
    Spec { key: "advancedGraphics/transferQueuesEnabled", label: "TRANSFER QUEUES", kind: Kind::Bool, help: [
        "Das Spiel lädt Daten über eigene Kopier-Warteschlangen. AUS nur zum Testen.",
        "The game loads data through copy queues of its own. OFF only for tests."] },
    // Seen: false.
    Spec { key: "advancedGraphics/treeTessellationEnabled", label: "TREE TESSELLATION", kind: Kind::Bool, help: [
        "Feiner unterteilte Bäume. AN ist mit diesem Fork ungetestet und kann Bildfehler bringen.",
        "Finer-cut trees. ON is untested with this fork and may break the picture."] },
    // Seen: 0.
    Spec { key: "advancedGraphics/vehicleLodBias", label: "VEHICLE LOD BIAS", kind: float(-1.0, 1.0, 0.1), help: [
        "Verschiebt die Detailstufen von Fahrzeugen. Welche Richtung mehr Detail gibt, ist nicht gemessen.",
        "Shifts vehicle detail levels. Which way gives more detail is not measured."] },
    // Seen: 2 (Series X) and 0 (Series S).
    Spec { key: "advancedGraphics/vehicleHDCount", label: "HD VEHICLES", kind: int(0, 4, 1), help: [
        "Wie viele Fahrzeuge zugleich in HD erscheinen (Series X 2, Series S 0). Mehr braucht Grafikspeicher.",
        "How many vehicles show in HD at once (Series X 2, Series S 0). More needs GPU memory."] },
    // Seen: false.
    Spec { key: "advancedGraphics/volumetricsRaymarchResolutionUnclamped", label: "FULL-RES VOLUMETRICS", kind: Kind::Bool, help: [
        "Nebel und Lichtstrahlen ohne Auflösungsgrenze. AN kostet vermutlich mehr Grafikzeit.",
        "Fog and light shafts without a resolution cap. ON likely costs more GPU time."] },
    // Seen: 512 by 256.
    Spec { key: "advancedGraphics/waterReflectionResX", label: "WATER REFLECTION WIDTH", kind: int(128, 1024, 128), help: [
        "Breite der Wasserspiegelung in Pixeln. Mehr ist schärfer und kostet Grafikzeit.",
        "Width of the water reflection in pixels. More is sharper and costs GPU time."] },
    Spec { key: "advancedGraphics/waterReflectionResY", label: "WATER REFLECTION HEIGHT", kind: int(64, 512, 64), help: [
        "Höhe der Wasserspiegelung in Pixeln. Mehr ist schärfer und kostet Grafikzeit.",
        "Height of the water reflection in pixels. More is sharper and costs GPU time."] },
    Spec { key: "advancedGraphics/waterReflectionSSR", label: "WATER SCREEN REFLECTIONS", kind: Kind::Bool, help: [
        "Zusätzliche Spiegelungen aus dem Bild auf dem Wasser. AUS spart etwas Arbeit.",
        "Extra reflections from the picture on the water. OFF saves some work."] },
    // Seen: 0 in both.
    Spec { key: "advancedGraphics/worldHeightShadowQuality", label: "TERRAIN SHADOWS", kind: float(0.0, 1.0, 0.25), help: [
        "Qualität großer Geländeschatten. Gesehen: 0. Höher kostet Grafikzeit. Bereich angenommen.",
        "Quality of large terrain shadows. Seen at 0. Higher costs GPU time. Range assumed."] },
    Spec { key: "advancedGraphics/mapMSAA", label: "MAP ANTIALIASING", kind: Kind::Bool, help: [
        "Glattere Kanten auf der Karte im Pausenmenü (angenommen).",
        "Smoother edges on the pause menu's map (assumed)."] },
    // Seen: false.
    Spec { key: "advancedGraphics/vrsEnabled", label: "VARIABLE RATE SHADING", kind: Kind::Bool, help: [
        "Färbt Bildteile gröber, um Zeit zu sparen. AN ist mit diesem Fork ungetestet.",
        "Shades parts of the picture coarser to save time. ON is untested with this fork."] },
    // Seen: 0 (Series X) and -1.5 (Series S).
    Spec { key: "advancedGraphics/manualMipBias", label: "TEXTURE MIP BIAS", kind: float(-2.0, 1.0, 0.25), help: [
        "Negativ: schärfere Texturen, mehr Flimmern (Series S -1.5, Series X 0). Positiv: weicher.",
        "Negative: sharper textures, more shimmer (Series S -1.5, Series X 0). Positive: softer."] },
    // Seen: 30.
    Spec { key: "video/frameRateLimit", label: "FRAME RATE LIMIT (GAME)", kind: int(30, 120, 30), help: FPS_HELP },
    Spec { key: "audio/lowFrequencySoundUpdate", label: "LOW-RATE SOUND UPDATE", kind: Kind::Bool, help: [
        "Der Ton wird seltener berechnet: etwas weniger CPU-Arbeit, vielleicht ungenauerer Ton.",
        "Sound is worked out less often: a little less CPU work, maybe less exact sound."] },
];

/// The option of `key`, if the menu offers it.
pub fn spec(key: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.key == key)
}

fn bad(text: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, text.into())
}

/// `settings.xml` as read: its text, and where in it each value stands.
pub struct Doc {
    text: String,
    /// The path of each `<name value="..." />` (groups and name, `/` between, the root left
    /// out) and the bytes of its value, between the quotes, in the order of the file.
    values: Vec<(String, std::ops::Range<usize>)>,
}

impl Doc {
    /// Reads the text of the game's settings file. Refused: not that file's root, a tag that
    /// does not end, or groups that do not close.
    pub fn parse(text: String) -> io::Result<Doc> {
        let mut values = Vec::new();
        let mut open: Vec<String> = Vec::new();
        let mut rooted = false;
        let mut at = 0;
        while let Some(found) = text[at..].find('<') {
            let start = at + found + 1;
            let end = start + text[start..].find('>').ok_or_else(|| bad("a tag does not end"))?;
            at = end + 1;
            let tag = &text[start..end];
            if tag.starts_with('?') || tag.starts_with('!') {
                continue;
            }
            if let Some(name) = tag.strip_prefix('/') {
                if open.pop().as_deref() != Some(name.trim()) {
                    return Err(bad(format!("</{}> closes nothing open", name.trim())));
                }
                continue;
            }
            let lone = tag.ends_with('/');
            let body = tag.strip_suffix('/').unwrap_or(tag);
            let name = body.split_whitespace().next().ok_or_else(|| bad("a tag without a name"))?;
            if open.is_empty() {
                if name != ROOT || rooted {
                    return Err(bad(format!("<{name}> where {ROOT} was expected")));
                }
                rooted = true;
            }
            if !lone {
                open.push(name.to_owned());
                continue;
            }
            if open.is_empty() {
                return Err(bad("an empty root"));
            }
            const VALUE: &str = " value=\"";
            if let Some(v) = body.find(VALUE) {
                let from = start + v + VALUE.len();
                let len = text[from..end].find('"').ok_or_else(|| bad(format!("<{name}>'s value does not end")))?;
                let key = open[1..].iter().map(String::as_str).chain([name]).collect::<Vec<_>>().join("/");
                values.push((key, from..from + len));
            }
        }
        if !rooted {
            return Err(bad(format!("no {ROOT}")));
        }
        if let Some(name) = open.last() {
            return Err(bad(format!("<{name}> is not closed")));
        }
        Ok(Doc { text, values })
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The paths of the values, in the order of the file.
    pub fn keys(&self) -> impl Iterator<Item = &str> {
        self.values.iter().map(|(k, _)| k.as_str())
    }

    /// The value of `key`, as written.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.values.iter().find(|(k, _)| k == key).map(|(_, r)| &self.text[r.clone()])
    }

    /// Writes `value` between the quotes of `key` (every one of that path), leaving every other
    /// byte as it was. False: no such value, or one that would end the attribute.
    pub fn set(&mut self, key: &str, value: &str) -> bool {
        if value.contains(['"', '<', '>', '&']) || !self.values.iter().any(|(k, _)| k == key) {
            return false;
        }
        // The values after a spliced one move by what it grew or shrank.
        let mut shift = 0isize;
        for (k, range) in &mut self.values {
            let start = range.start.wrapping_add_signed(shift);
            let mut end = range.end.wrapping_add_signed(shift);
            if k == key {
                self.text.replace_range(start..end, value);
                shift += value.len() as isize - (end - start) as isize;
                end = start + value.len();
            }
            *range = start..end;
        }
        true
    }
}

/// Why a value typed is refused, said in the menu's note line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reject {
    Empty,
    Comma,
    TwoPoints,
    PointInWhole,
    Minus,
    NotANumber,
    TooManyDecimals,
    TooLong,
    OutOfRange,
}

/// The most characters a value typed may have.
const LONGEST: usize = 12;
/// The decimal places of the file's decimals (`%f`).
const PLACES: usize = 6;

impl Reject {
    /// The note for it (both languages, within the menu's 60 columns).
    pub fn say(self, kind: Kind) -> String {
        match self {
            Reject::Empty => "LEER: ERST ZIFFERN TIPPEN / EMPTY: TYPE DIGITS".to_owned(),
            Reject::Comma => "KEIN KOMMA, PUNKT NEHMEN / NO COMMA, USE A POINT".to_owned(),
            Reject::TwoPoints => "NUR EIN PUNKT / ONLY ONE POINT".to_owned(),
            Reject::PointInWhole => "GANZZAHL, KEIN PUNKT / WHOLE NUMBER, NO POINT".to_owned(),
            Reject::Minus => "MINUS HIER NICHT ERLAUBT / NO MINUS HERE".to_owned(),
            Reject::NotANumber => "KEINE ZAHL / NOT A NUMBER".to_owned(),
            Reject::TooManyDecimals => "HÖCHSTENS 6 NACHKOMMASTELLEN / AT MOST 6 DECIMALS".to_owned(),
            Reject::TooLong => "ZU LANG / TOO LONG".to_owned(),
            Reject::OutOfRange => match kind.range() {
                Some((min, max)) => format!("NUR / ONLY {min} BIS / TO {max}"),
                None => "NUR / ONLY TRUE, FALSE".to_owned(),
            },
        }
    }
}

/// Whether `c` may follow `typed` in the input of a value of `kind`: digits; a minus first, if
/// the value may be negative; one point, in a decimal, with at most six places after it. A
/// comma is refused, never read as a point.
pub fn typed(kind: Kind, typed: &str, c: char) -> Result<(), Reject> {
    let decimal = matches!(kind, Kind::Float { .. });
    if typed.chars().count() >= LONGEST {
        return Err(Reject::TooLong);
    }
    match c {
        '0'..='9' => match typed.split_once('.') {
            Some((_, places)) if places.len() >= PLACES => Err(Reject::TooManyDecimals),
            _ => Ok(()),
        },
        '-' if typed.is_empty() && kind.negative() => Ok(()),
        '-' => Err(Reject::Minus),
        '.' if !decimal => Err(Reject::PointInWhole),
        '.' if typed.contains('.') => Err(Reject::TwoPoints),
        '.' => Ok(()),
        ',' => Err(Reject::Comma),
        _ => Err(Reject::NotANumber),
    }
}

/// A value typed for `kind`, checked whole and written as the file writes it: a whole number as
/// such, a decimal with six places. A decimal may be typed without its point (`2`).
pub fn parse_input(kind: Kind, text: &str) -> Result<String, Reject> {
    let Some((min, max)) = kind.range() else { return Err(Reject::NotANumber) };
    let decimal = matches!(kind, Kind::Float { .. });
    if text.is_empty() {
        return Err(Reject::Empty);
    }
    if text.contains(',') {
        return Err(Reject::Comma);
    }
    if text.chars().count() > LONGEST {
        return Err(Reject::TooLong);
    }
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    if unsigned.contains('-') || (unsigned.len() != text.len() && !kind.negative()) {
        return Err(Reject::Minus);
    }
    let points = unsigned.matches('.').count();
    if points > 0 && !decimal {
        return Err(Reject::PointInWhole);
    }
    if points > 1 {
        return Err(Reject::TwoPoints);
    }
    let (whole, places) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    let digits = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    if !digits(whole) || (points == 1 && !digits(places)) {
        return Err(Reject::NotANumber);
    }
    if places.len() > PLACES {
        return Err(Reject::TooManyDecimals);
    }
    let value: f64 = text.parse().map_err(|_| Reject::NotANumber)?;
    if !(min..=max).contains(&value) {
        return Err(Reject::OutOfRange);
    }
    Ok(written(kind, value))
}

/// `value` as the file writes it for `kind` (a switch: `true` unless zero).
pub fn written(kind: Kind, value: f64) -> String {
    match kind {
        Kind::Bool => (value != 0.0).to_string(),
        Kind::Int { .. } => format!("{}", value.round() as i64),
        // No `-0.000000`.
        Kind::Float { .. } => format!("{:.6}", if value == 0.0 { 0.0 } else { value }),
    }
}

/// Whether `value`, as the file holds it, is one the menu would write for `kind`.
pub fn valid(kind: Kind, value: &str) -> bool {
    match kind {
        Kind::Bool => matches!(value, "true" | "false"),
        _ => parse_input(kind, value).is_ok_and(|v| v == value),
    }
}

/// The value a slider step `step` (+1 / -1) from `now` gives: a switch flips; a number moves by
/// its step and stays in its range (one outside it, or unreadable, comes back to the nearer end).
pub fn stepped(kind: Kind, now: &str, step: i32) -> String {
    match kind {
        Kind::Bool => (now != "true").to_string(),
        Kind::Int { min, max, step: by } => {
            let v = now.parse::<i64>().unwrap_or(if step > 0 { min } else { max });
            (v.saturating_add(by * i64::from(step))).clamp(min, max).to_string()
        }
        Kind::Float { min, max, step: by } => {
            let v = now.parse::<f64>().ok().filter(|v| v.is_finite()).unwrap_or(if step > 0 { min } else { max });
            // Rounded to the file's places, so steps of 0.1 do not drift.
            let next = ((v + by * f64::from(step)) * 1e6).round() / 1e6;
            written(kind, next.clamp(min, max))
        }
    }
}

/// Where a number stands in its range, 0 to 1 (the slider's bar).
pub fn fraction(kind: Kind, now: &str) -> Option<f64> {
    let (min, max) = kind.range()?;
    let v: f64 = now.parse().ok()?;
    Some(((v - min) / (max - min)).clamp(0.0, 1.0))
}

/// Writes `bytes` beside `path` and renames that over it: a reader sees the old file or the new
/// one, never half of one.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path.file_name().ok_or_else(|| bad("no file name"))?.to_string_lossy();
    let temp = path.with_file_name(format!("{name}.victory-new"));
    let written = std::fs::write(&temp, bytes).and_then(|()| std::fs::rename(&temp, path));
    if written.is_err() {
        let _ = std::fs::remove_file(&temp);
    }
    written
}

/// Writes `text` over the settings file at `path`, keeping it first as [`BACKUP`] if there is
/// none yet. True: that backup was made now.
pub fn write_xml(path: &Path, text: &str) -> io::Result<bool> {
    let backup = path.with_file_name(BACKUP);
    let made = !backup.exists();
    if made {
        std::fs::copy(path, &backup)?;
    }
    write_atomic(path, text.as_bytes())?;
    Ok(made)
}

/// The kept values ([`KEPT`]): whether PERSISTENT is on, and the values SAVE wrote, by path.
#[derive(Debug, Default, PartialEq)]
pub struct Kept {
    pub on: bool,
    pub values: Vec<(String, String)>,
}

const PERSISTENT: &str = "PERSISTENT";

impl Kept {
    /// The file's text (`PERSISTENT=1`, then `path=value` lines); a missing file is off and empty.
    pub fn read(path: &Path) -> Kept {
        let text = std::fs::read_to_string(path).unwrap_or_default();
        let mut kept = Kept::default();
        for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            if k == PERSISTENT {
                kept.on = v == "1";
            } else if spec(k).is_some() {
                kept.values.retain(|(old, _)| old != k);
                kept.values.push((k.to_owned(), v.to_owned()));
            }
        }
        kept
    }

    pub fn write(&self, path: &Path) -> io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let mut text = String::from("# F1 GAME SETTINGS: the values SAVE wrote into the game's settings.xml.\r\n");
        text.push_str("# PERSISTENT=1: written into it again at every start; 0: only by SAVE.\r\n");
        text.push_str(&format!("{PERSISTENT}={}\r\n", u8::from(self.on)));
        for (k, v) in &self.values {
            text.push_str(&format!("{k}={v}\r\n"));
        }
        write_atomic(path, text.as_bytes())
    }

    /// `values` put over the ones kept (a path again: its new value).
    pub fn merge(&mut self, values: &[(String, String)]) {
        for (k, v) in values {
            self.values.retain(|(old, _)| old != k);
            self.values.push((k.clone(), v.clone()));
        }
    }
}

/// Puts the kept `values` into `doc`: only paths the menu offers ([`SPECS`]: never one the
/// launcher sets), only values it would write itself, only where the file already has that
/// value (nothing is added). The number of values changed.
pub fn apply(doc: &mut Doc, values: &[(String, String)]) -> usize {
    let mut changed = 0;
    for (key, value) in values {
        let Some(spec) = spec(key) else { continue };
        if !valid(spec.kind, value) || doc.get(key).is_none_or(|now| now == value) {
            continue;
        }
        if doc.set(key, value) {
            changed += 1;
        }
    }
    changed
}

/// At start, before the title runs (`apps/victory/src/run.rs`, after the save import, which can
/// replace `storage`): with PERSISTENT on, the kept values written into the settings file of the
/// data folder `data` (`<data>\<title id>`). A line for the console, if there is anything to say.
pub fn start(data: &Path) -> Option<String> {
    let kept = Kept::read(&kept_file()?);
    start_with(data, &kept)
}

fn start_with(data: &Path, kept: &Kept) -> Option<String> {
    if !kept.on || kept.values.is_empty() {
        return None;
    }
    let xml = xml_path(data);
    let Ok(text) = std::fs::read_to_string(&xml) else {
        return Some(format!("{} kept values wait: no {} yet (the game makes it at its first start)", kept.values.len(), xml.display()));
    };
    let mut doc = match Doc::parse(text) {
        Ok(doc) => doc,
        Err(e) => {
            tracing::warn!(error = %e, path = %xml.display(), "game settings: not read, kept values not written");
            return Some(format!("kept values not written: {} unreadable ({e})", xml.display()));
        }
    };
    let changed = apply(&mut doc, &kept.values);
    if changed == 0 {
        return None;
    }
    match write_xml(&xml, doc.text()) {
        Ok(_) => {
            tracing::info!(changed, path = %xml.display(), "game settings: kept values written (PERSISTENT)");
            Some(format!("{changed} kept values written into {} (PERSISTENT)", xml.display()))
        }
        Err(e) => {
            tracing::warn!(error = %e, path = %xml.display(), "game settings: kept values not written");
            Some(format!("kept values not written into {} ({e})", xml.display()))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The file's shape, as the game writes it (CRLF, two spaces a level), with a few values.
    const FILE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\r\n<rage__fwSystemSettingsCollection>\r\n  <versionMajor value=\"6\" />\r\n  <graphics>\r\n    <hdr value=\"false\" />\r\n    <gamma value=\"15\" />\r\n  </graphics>\r\n  <advancedGraphics>\r\n    <lodScale value=\"1.000000\" />\r\n    <manualMipBias value=\"0.000000\" />\r\n  </advancedGraphics>\r\n  <video>\r\n    <uiOverlay value=\"false\" />\r\n    <uiResolution>\r\n      <width value=\"0\" />\r\n      <height value=\"0\" />\r\n    </uiResolution>\r\n    <frameRateLimit value=\"30\" />\r\n  </video>\r\n  <videoCardDescription>Xbox Series X</videoCardDescription>\r\n</rage__fwSystemSettingsCollection>\r\n";

    #[test]
    fn reads_the_values_by_their_paths_and_keeps_every_byte() {
        let doc = Doc::parse(FILE.to_owned()).unwrap();
        assert_eq!(doc.text(), FILE);
        assert_eq!(
            doc.keys().collect::<Vec<_>>(),
            ["versionMajor", "graphics/hdr", "graphics/gamma", "advancedGraphics/lodScale", "advancedGraphics/manualMipBias", "video/uiOverlay", "video/uiResolution/width", "video/uiResolution/height", "video/frameRateLimit"]
        );
        assert_eq!(doc.get("advancedGraphics/lodScale"), Some("1.000000"));
        assert_eq!(doc.get("video/uiResolution/height"), Some("0"));
        assert_eq!(doc.get("videoCardDescription"), None);
    }

    #[test]
    fn a_new_value_changes_only_its_own_bytes() {
        let mut doc = Doc::parse(FILE.to_owned()).unwrap();
        assert!(doc.set("advancedGraphics/lodScale", "1.250000"));
        assert!(doc.set("graphics/gamma", "7"));
        assert!(doc.set("advancedGraphics/manualMipBias", "-1.500000"));
        assert!(doc.set("graphics/hdr", "true"));
        let want = FILE
            .replace("<lodScale value=\"1.000000\"", "<lodScale value=\"1.250000\"")
            .replace("<gamma value=\"15\"", "<gamma value=\"7\"")
            .replace("<manualMipBias value=\"0.000000\"", "<manualMipBias value=\"-1.500000\"")
            .replace("<hdr value=\"false\"", "<hdr value=\"true\"");
        assert_eq!(doc.text(), want);
        // The places after the spliced ones moved with them.
        assert_eq!(doc.get("video/frameRateLimit"), Some("30"));
        assert!(doc.set("video/frameRateLimit", "60"));
        assert_eq!(Doc::parse(doc.text().to_owned()).unwrap().get("video/frameRateLimit"), Some("60"));
        // Nothing that is not there, nothing that would end the attribute.
        assert!(!doc.set("advancedGraphics/grassLod", "1.000000"));
        assert!(!doc.set("graphics/gamma", "1\" x=\"2"));
    }

    #[test]
    fn another_file_is_refused() {
        for text in ["<other><a value=\"1\" /></other>", "<rage__fwSystemSettingsCollection><graphics>", "<rage__fwSystemSettingsCollection></graphics>", "<rage__fwSystemSettingsCollection", ""] {
            assert!(Doc::parse(text.to_owned()).is_err(), "{text}");
        }
    }

    const DECIMAL: Kind = Kind::Float { min: -2.0, max: 1.0, step: 0.25 };
    const POSITIVE: Kind = Kind::Float { min: 0.5, max: 1.5, step: 0.1 };
    const WHOLE: Kind = Kind::Int { min: 0, max: 30, step: 1 };

    #[test]
    fn typing_takes_digits_one_point_and_a_leading_minus_only() {
        assert_eq!(typed(DECIMAL, "", '-'), Ok(()));
        assert_eq!(typed(DECIMAL, "-1", '.'), Ok(()));
        assert_eq!(typed(DECIMAL, "-1.", '5'), Ok(()));
        assert_eq!(typed(DECIMAL, "1.5", '.'), Err(Reject::TwoPoints));
        assert_eq!(typed(DECIMAL, "1", ','), Err(Reject::Comma));
        assert_eq!(typed(DECIMAL, "1", '-'), Err(Reject::Minus));
        assert_eq!(typed(DECIMAL, "1.123456", '7'), Err(Reject::TooManyDecimals));
        assert_eq!(typed(POSITIVE, "", '-'), Err(Reject::Minus));
        assert_eq!(typed(WHOLE, "1", '.'), Err(Reject::PointInWhole));
        assert_eq!(typed(WHOLE, "1", ','), Err(Reject::Comma));
        assert_eq!(typed(WHOLE, "1", 'e'), Err(Reject::NotANumber));
        assert_eq!(typed(WHOLE, "123456789012", '3'), Err(Reject::TooLong));
    }

    #[test]
    fn a_value_typed_is_checked_whole_and_written_as_the_file_writes_it() {
        assert_eq!(parse_input(DECIMAL, "-1.5"), Ok("-1.500000".to_owned()));
        assert_eq!(parse_input(DECIMAL, "1"), Ok("1.000000".to_owned()));
        assert_eq!(parse_input(DECIMAL, "-0"), Ok("0.000000".to_owned()));
        assert_eq!(parse_input(DECIMAL, "0.123456"), Ok("0.123456".to_owned()));
        assert_eq!(parse_input(DECIMAL, "0,5"), Err(Reject::Comma));
        assert_eq!(parse_input(DECIMAL, "0.5.1"), Err(Reject::TwoPoints));
        assert_eq!(parse_input(DECIMAL, "1-"), Err(Reject::Minus));
        assert_eq!(parse_input(DECIMAL, "--1"), Err(Reject::Minus));
        assert_eq!(parse_input(DECIMAL, ".5"), Err(Reject::NotANumber));
        assert_eq!(parse_input(DECIMAL, "5."), Err(Reject::NotANumber));
        assert_eq!(parse_input(DECIMAL, "-"), Err(Reject::NotANumber));
        assert_eq!(parse_input(DECIMAL, ""), Err(Reject::Empty));
        assert_eq!(parse_input(DECIMAL, "0.1234567"), Err(Reject::TooManyDecimals));
        // The ends are in the range, a hair past them is not.
        assert_eq!(parse_input(DECIMAL, "-2"), Ok("-2.000000".to_owned()));
        assert_eq!(parse_input(DECIMAL, "1.000000"), Ok("1.000000".to_owned()));
        assert_eq!(parse_input(DECIMAL, "1.000001"), Err(Reject::OutOfRange));
        assert_eq!(parse_input(DECIMAL, "-2.25"), Err(Reject::OutOfRange));
        assert_eq!(parse_input(POSITIVE, "-1"), Err(Reject::Minus));
        assert_eq!(parse_input(POSITIVE, "0.4"), Err(Reject::OutOfRange));
        assert_eq!(parse_input(WHOLE, "30"), Ok("30".to_owned()));
        assert_eq!(parse_input(WHOLE, "007"), Ok("7".to_owned()));
        assert_eq!(parse_input(WHOLE, "31"), Err(Reject::OutOfRange));
        assert_eq!(parse_input(WHOLE, "1.0"), Err(Reject::PointInWhole));
        assert_eq!(parse_input(WHOLE, "-1"), Err(Reject::Minus));
        assert_eq!(parse_input(WHOLE, "1e1"), Err(Reject::NotANumber));
        assert_eq!(parse_input(Kind::Bool, "1"), Err(Reject::NotANumber));
        for r in [Reject::Empty, Reject::Comma, Reject::TwoPoints, Reject::PointInWhole, Reject::Minus, Reject::NotANumber, Reject::TooManyDecimals, Reject::TooLong, Reject::OutOfRange] {
            for kind in [DECIMAL, POSITIVE, WHOLE, Kind::Bool] {
                assert!(r.say(kind).chars().count() <= 60, "{}", r.say(kind));
            }
        }
        assert_eq!(Reject::OutOfRange.say(DECIMAL), "NUR / ONLY -2 BIS / TO 1");
    }

    #[test]
    fn the_slider_steps_within_its_range_and_switches_flip() {
        assert_eq!(stepped(POSITIVE, "1.000000", 1), "1.100000");
        assert_eq!(stepped(POSITIVE, "0.800000", -1), "0.700000");
        let mut v = "0.500000".to_owned();
        for _ in 0..10 {
            v = stepped(POSITIVE, &v, 1);
        }
        assert_eq!(v, "1.500000");
        assert_eq!(stepped(POSITIVE, &v, 1), "1.500000");
        assert_eq!(stepped(POSITIVE, "9.000000", -1), "1.500000");
        assert_eq!(stepped(DECIMAL, "0.000000", -1), "-0.250000");
        assert_eq!(stepped(DECIMAL, "-0.250000", 1), "0.000000");
        assert_eq!(stepped(WHOLE, "30", 1), "30");
        assert_eq!(stepped(WHOLE, "0", -1), "0");
        assert_eq!(stepped(Kind::Int { min: 30, max: 120, step: 30 }, "30", 1), "60");
        assert_eq!(stepped(Kind::Bool, "true", 1), "false");
        assert_eq!(stepped(Kind::Bool, "false", -1), "true");
        assert_eq!(fraction(POSITIVE, "1.000000"), Some(0.5));
        assert_eq!(fraction(Kind::Bool, "true"), None);
    }

    /// Every range holds what the files showed, every step fits it, every label fits the menu,
    /// and nothing the launcher sets is offered.
    #[test]
    fn every_option_holds_its_seen_values() {
        let seen = [
            ("graphics/gamma", "15"), ("graphics/gamma", "20"), ("advancedGraphics/grassLod", "0.800000"),
            ("advancedGraphics/grassLod", "1.000000"), ("advancedGraphics/manualMipBias", "-1.500000"),
            ("advancedGraphics/manualMipBias", "0.000000"), ("advancedGraphics/decorationResolutionShift", "1"),
            ("advancedGraphics/vehicleHDCount", "0"), ("advancedGraphics/vehicleHDCount", "2"),
            ("advancedGraphics/texLodScale_Mat_High", "0.250000"), ("advancedGraphics/texLodScale_SLOD4", "32.000000"),
            ("advancedGraphics/motionBlurLimit", "16.000000"), ("advancedGraphics/fsrSharpen", "0.200000"),
            ("graphics/desiredFPS", "30"), ("video/frameRateLimit", "30"), ("graphics/hdrPeakBrightness", "1000"),
        ];
        for (key, value) in seen {
            assert!(valid(spec(key).expect(key).kind, value), "{key}={value}");
        }
        for (i, s) in SPECS.iter().enumerate() {
            assert!(s.label.len() <= 24, "{}", s.label);
            assert!(SPECS[..i].iter().all(|o| o.key != s.key), "{} twice", s.key);
            match s.kind {
                Kind::Int { min, max, step } => assert!(min < max && step > 0 && step <= max - min, "{}", s.key),
                Kind::Float { min, max, step } => assert!(min < max && step > 0.0 && step <= max - min, "{}", s.key),
                Kind::Bool => {}
            }
        }
        for key in ["video/uiOverlay", "video/uiResolution/width", "video/resolutionFullscreen/width", "graphics/fsrQuality", "videoCardDescription", "versionMajor"] {
            assert!(spec(key).is_none(), "{key}");
        }
    }

    #[test]
    fn kept_values_go_into_the_file_at_the_start_and_nothing_else_changes() {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("7952987A");
        let xml = xml_path(&data);
        std::fs::create_dir_all(xml.parent().unwrap()).unwrap();
        std::fs::write(&xml, FILE).unwrap();
        let mut kept = Kept {
            on: false,
            values: vec![
                ("advancedGraphics/lodScale".into(), "1.200000".into()),
                // Never written: the launcher's, out of range, not in the file, not the file's form.
                ("video/uiOverlay".into(), "true".into()),
                ("graphics/gamma".into(), "99".into()),
                ("advancedGraphics/grassLod".into(), "0.800000".into()),
                ("advancedGraphics/manualMipBias".into(), "-1,5".into()),
            ],
        };
        // Off: nothing.
        assert_eq!(start_with(&data, &kept), None);
        assert_eq!(std::fs::read_to_string(&xml).unwrap(), FILE);
        kept.on = true;
        let line = start_with(&data, &kept).expect("said");
        assert!(line.starts_with("1 kept values written"), "{line}");
        let want = FILE.replace("<lodScale value=\"1.000000\"", "<lodScale value=\"1.200000\"");
        assert_eq!(std::fs::read_to_string(&xml).unwrap(), want);
        // The first write kept the file as it was; a later one leaves that backup alone.
        let backup = xml.with_file_name(BACKUP);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), FILE);
        // The game wrote its own value again: the next start puts the kept one back.
        std::fs::write(&xml, FILE).unwrap();
        assert!(start_with(&data, &kept).is_some());
        assert_eq!(std::fs::read_to_string(&xml).unwrap(), want);
        assert_eq!(std::fs::read_to_string(&backup).unwrap(), FILE);
        // Already so: nothing written, nothing said.
        assert_eq!(start_with(&data, &kept), None);
        assert!(!xml.with_file_name("settings.xml.victory-new").exists());
        // No file yet: said, nothing made.
        std::fs::remove_file(&xml).unwrap();
        assert!(start_with(&data, &kept).unwrap().contains("wait"));
        assert!(!xml.exists());
    }

    /// A real file (`VICTORY_TEST_GAME_SETTINGS_XML`, only read): read whole, every option the
    /// menu offers is there with a value it accepts, and setting each to itself changes no byte.
    #[test]
    fn a_real_settings_file_reads_back_byte_for_byte() {
        let Some(path) = std::env::var_os("VICTORY_TEST_GAME_SETTINGS_XML") else { return };
        let text = std::fs::read_to_string(&path).unwrap();
        let mut doc = Doc::parse(text.clone()).unwrap();
        for spec in SPECS {
            let value = doc.get(spec.key).unwrap_or_else(|| panic!("{} missing", spec.key)).to_owned();
            assert!(valid(spec.kind, &value), "{}={value}", spec.key);
            assert!(doc.set(spec.key, &value));
        }
        assert_eq!(doc.text(), text);
    }

    #[test]
    fn the_kept_file_round_trips() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(KEPT);
        assert_eq!(Kept::read(&path), Kept::default());
        let mut kept = Kept { on: true, values: vec![("advancedGraphics/lodScale".into(), "1.200000".into())] };
        kept.merge(&[("advancedGraphics/lodScale".into(), "1.300000".into()), ("graphics/gamma".into(), "18".into())]);
        kept.write(&path).unwrap();
        let text = std::fs::read_to_string(&path).unwrap();
        assert!(text.contains("PERSISTENT=1\r\nadvancedGraphics/lodScale=1.300000\r\ngraphics/gamma=18\r\n"), "{text}");
        assert_eq!(Kept::read(&path), kept);
        // A path the menu does not offer is not read back.
        std::fs::write(&path, "PERSISTENT=0\r\nvideo/uiOverlay=true\r\ngraphics/gamma=18\r\n").unwrap();
        assert_eq!(Kept::read(&path), Kept { on: false, values: vec![("graphics/gamma".into(), "18".into())] });
    }
}
