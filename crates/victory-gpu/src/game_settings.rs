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
//! The ranges, steps and defaults ([`SPECS`], [`Bound`]) are the title's own limits for these
//! settings (numbers only; one option, `decorationResolutionShift`, has none and keeps an assumed
//! range). Where a step is not given, the slider's is ours; where the title's default lies below
//! its own minimum (two `texLodScale_Mat_*`), the range starts at the default.

use std::io;
use std::path::{Path, PathBuf};

/// The file, from `<data>\<title id>`.
pub const XML: [&str; 3] = ["storage", "settings", "settings.xml"];
/// What the first write keeps, beside the file.
pub const BACKUP: &str = "settings.xml.victory-backup";
/// The kept values (PERSISTENT), beside the F1 menu's `victory-settings.txt`.
pub const KEPT: &str = "victory-game-settings.txt";
pub const ROOT: &str = "rage__fwSystemSettingsCollection";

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
/// the menu, its kind, and what it does in German and in English (the F1 help, `host::menu::help`:
/// its seen values, an everyday likeness, what it costs, when to change it; "angenommen" /
/// "assumed" where the file's comments do not say).
pub struct Spec {
    pub key: &'static str,
    pub label: &'static str,
    pub kind: Kind,
    /// The title's own default, as the file writes it.
    pub default: &'static str,
    /// Where [`Spec::kind`]'s range comes from.
    pub bound: Bound,
    pub help: [&'static str; 2],
}

/// How an option's range ([`Spec::kind`]) is known. The numbers are the bounds, steps and
/// defaults the title itself gives its settings (its parser's limits for `fwSystemSettings`, read
/// from the executable once, 2026-11-29; only these numbers are kept here): the title clamps a
/// value outside them, so they are hard limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bound {
    /// The title gives the range (false: none is known, ours is assumed).
    pub known: bool,
    /// Its minimum was a zeroed value (very likely 0, not certain).
    pub min_likely_zero: bool,
    /// The title gives no step: the slider's is ours.
    pub step_ours: bool,
    /// The title's minimum, where its own default lies below it (then the range starts at the default).
    pub title_min: Option<f64>,
    /// The title has two records of this name with different maxima (1 and 4); the larger is kept.
    pub two_records: bool,
}

impl Bound {
    pub const TITLE: Bound = Bound { known: true, min_likely_zero: false, step_ours: false, title_min: None, two_records: false };
    pub const MIN_LIKELY_ZERO: Bound = Bound { min_likely_zero: true, ..Bound::TITLE };
    pub const STEP_OURS: Bound = Bound { step_ours: true, ..Bound::TITLE };
    pub const MIN_LIKELY_ZERO_STEP_OURS: Bound = Bound { min_likely_zero: true, step_ours: true, ..Bound::TITLE };
    pub const ASSUMED: Bound = Bound { known: false, step_ours: true, ..Bound::TITLE };
    pub const TWO_RECORDS: Bound = Bound { min_likely_zero: true, two_records: true, ..Bound::TITLE };
    pub const fn below_min(min: f64) -> Bound {
        Bound { step_ours: true, title_min: Some(min), ..Bound::TITLE }
    }
}

const fn int(min: i64, max: i64, step: i64) -> Kind {
    Kind::Int { min, max, step }
}
const fn float(min: f64, max: f64, step: f64) -> Kind {
    Kind::Float { min, max, step }
}

const TEX_HELP: [&str; 2] = [
    "Wie fein die Texturen dieser Gruppe aus der Nähe und Ferne geladen werden, wie die Auflösung von Tapeten in einem Haus. Welche Richtung schärfer ist, ist nicht gemessen; der gesehene Wert steht im Namen der Gruppe (angenommen). Höhere Schärfe braucht vermutlich mehr Grafikspeicher. In kleinen Schritten probieren und vergleichen.",
    "How finely the textures of this group are loaded near and far, like the resolution of the wallpaper in a house. Which way is sharper is not measured; the value seen is in the group's name (assumed). More sharpness likely needs more graphics memory. Try small steps and compare.",
];
const FPS_HELP: [&str; 2] = [
    "Die Bildrate, die das Spiel selbst anstrebt (gesehen: 30). Der Launcher gibt dem Spiel aber seine eigene (BILDRATEN-GRENZE im VIctory-Menü), daher wirkt dieser Wert dann vermutlich nicht, wie ein zweites Lenkrad auf dem Beifahrersitz. Lieber die BILDRATEN-GRENZE ändern.",
    "The frame rate the game itself aims for (seen: 30). The launcher gives the game its own (FRAME RATE CAP in the VIctory menu), so this likely has no effect then, like a second steering wheel on the passenger side. Change FRAME RATE CAP instead.",
];

/// Every option the menu offers, in its order. The ranges: see the module's note.
#[rustfmt::skip]
pub const SPECS: &[Spec] = &[
    // Seen: false in both files. The host's swap chain is SDR.
    Spec { key: "graphics/hdr", label: "HDR", kind: Kind::Bool, default: "true", bound: Bound::TITLE, help: [
        "Das HDR-Bild des Spiels (größerer Helligkeitsumfang). Gesehen: AUS. Dieser Fork zeigt aber ein SDR-Bild, AN ist ungetestet und kann die Farben verfälschen, wie ein Dia, das für einen helleren Projektor belichtet wurde. AUS lassen.",
        "The game's HDR picture (a wider range of brightness). Seen: OFF. This fork shows an SDR picture, though: ON is untested and may distort the colours, like a slide exposed for a brighter projector. Leave it OFF."] },
    // Seen: 50.
    Spec { key: "graphics/hdrIntensity", label: "HDR INTENSITY", kind: int(0, 100, 5), default: "50", bound: Bound::MIN_LIKELY_ZERO, help: [
        "Stärke des HDR-Effekts, wie der Kontrastregler eines Fernsehers. Gesehen: 50; Wirkt nur mit HDR an, das hier ungetestet ist.",
        "Strength of the HDR effect, like a TV's contrast knob. Seen: 50. Only works with HDR on, which is untested here."] },
    // Seen: 1000 (the game's default for the game, 600 for its menus).
    Spec { key: "graphics/hdrPeakBrightness", label: "HDR PEAK NITS", kind: int(300, 10000, 100), default: "1000", bound: Bound::TITLE, help: [
        "Die hellste Stufe des HDR-Bildes in Nits, passend zur Spitzenhelligkeit des Bildschirms, wie die Höchstlautstärke an die Boxen anpassen. Gesehen: 1000 (600 für die Menüs). Nur mit HDR an, das hier ungetestet ist.",
        "The brightest level of the HDR picture in nits, to match the screen's peak brightness, like setting the top volume to suit the speakers. Seen: 1000 (600 for the menus). Only with HDR on, which is untested here."] },
    // Seen: 50.
    Spec { key: "graphics/hdrBlackLevels", label: "HDR BLACK LEVEL", kind: int(0, 100, 5), default: "50", bound: Bound::MIN_LIKELY_ZERO, help: [
        "Wie dunkel Schwarz im HDR-Bild wird, wie der Schwarzwert eines Fernsehers. Gesehen: 50. Nur mit HDR an, das hier ungetestet ist.",
        "How dark black is in the HDR picture, like a TV's black level. Seen: 50. Only with HDR on, which is untested here."] },
    Spec { key: "graphics/hdrFilmicMode", label: "HDR FILMIC MODE", kind: Kind::Bool, default: "true", bound: Bound::TITLE, help: [
        "Ein filmischer Bildlook für HDR, wie ein Kinofilter auf der Kamera.. Nur mit HDR an, das hier ungetestet ist.",
        "A filmic look for HDR, like a cinema filter on a camera.. Only with HDR on, which is untested here."] },
    // Seen: 15 and 20.
    Spec { key: "graphics/gamma", label: "GAMMA (BRIGHTNESS)", kind: int(0, 30, 1), default: "15", bound: Bound::MIN_LIKELY_ZERO, help: [
        "Die Helligkeit des Bildes, wie im Menü des Spiels, wie der Helligkeitsregler am Bildschirm. Höher ist heller; zu hoch wirkt grau. Gesehen: 15 und 20. Ändern, wenn dunkle Stellen absaufen oder alles blass wirkt.",
        "The picture's brightness, as in the game's menu, like the brightness knob on a screen. Higher is brighter; too high looks gray. Seen: 15 and 20. Change it if dark places drown or everything looks pale."] },
    // Seen: 0. Off, 2x, 4x, 8x, 16x assumed.
    Spec { key: "graphics/anisotropicFiltering", label: "ANISOTROPIC FILTERING", kind: int(0, 4, 1), default: "0", bound: Bound::MIN_LIKELY_ZERO_STEP_OURS, help: [
        "Hält Texturen in schrägem Blick scharf, etwa Straßen und Wege in der Ferne, wie eine Brille für den Blick in die Weite. Gesehen: 0; die Stufen 0 bis 4 stehen vermutlich für aus, 2x, 4x, 8x und 16x (angenommen). Wie in RDR2 (gleiche Engine), hier nicht gemessen: kostete dort nur etwa 1 bis 2 % Leistung. Mit einer starken Karte erhöhen.",
        "Keeps textures sharp at an angle, roads and paths in the distance for instance, like glasses for looking far. Seen: 0; the steps 0 to 4 likely stand for off, 2x, 4x, 8x and 16x (assumed). As in RDR2 (same engine), not measured here: it cost only about 1 to 2 % there. Raise it with a strong card."] },
    // Seen: 30.
    Spec { key: "graphics/desiredFPS", label: "DESIRED FPS (GAME)", kind: int(30, 500, 10), default: "30", bound: Bound::TITLE, help: FPS_HELP },
    Spec { key: "advancedGraphics/asyncComputeEnabled", label: "ASYNC COMPUTE", kind: Kind::Bool, default: "true", bound: Bound::TITLE, help: [
        "Lässt Grafikarbeiten nebeneinander laufen, wie auf der Konsole, wie zwei Köche in einer Küche.. AUS nur zum Testen, wenn Bildfehler auftreten.",
        "Lets graphics work run side by side, as on the console, like two cooks in one kitchen.. OFF only to test picture faults."] },
    Spec { key: "advancedGraphics/damageModelsEnabled", label: "DAMAGE MODELS", kind: Kind::Bool, default: "true", bound: Bound::TITLE, help: [
        "Sichtbare Schäden an Fahrzeugen und Dingen, wie Beulen nach einem Unfall.. AUS spart etwas Arbeit und sieht schlichter aus.",
        "Visible damage on vehicles and things, like dents after a crash.. OFF saves some work and looks plainer."] },
    // Seen: 0 (Series X) and 1 (Series S).
    Spec { key: "advancedGraphics/decorationResolutionShift", label: "DECORATION RES SHIFT", kind: int(0, 2, 1), default: "1", bound: Bound::ASSUMED, help: [
        "Verkleinert die Auflösung von Deko-Details (Aufkleber, Schmutz, Kleinkram), wie ein Poster, das gröber gedruckt wird. Gesehen: 0 (Series X) und 1 (Series S). Höher ist gröber und spart Arbeit.",
        "Lowers the resolution of decoration detail (decals, dirt, small things), like a poster printed coarser. Seen: 0 (Series X) and 1 (Series S). Higher is coarser and saves work."] },
    // Seen: 0 in both.
    Spec { key: "advancedGraphics/directionalScreenSpaceShadowQuality", label: "SCREEN SPACE SHADOWS", kind: float(0.0, 1.0, 0.1), default: "0.000000", bound: Bound::MIN_LIKELY_ZERO, help: [
        "Feine Sonnenschatten, aus dem fertigen Bild berechnet, etwa unter kleinen Kanten, wie Feinschliff mit einem dünnen Pinsel. Gesehen: 0 auf beiden Konsolen. Höher kostet Grafikzeit.",
        "Fine sun shadows made from the finished picture, under small edges for instance, like detail work with a thin brush. Seen: 0 on both consoles. Higher costs GPU time."] },
    // Seen: 0.2. FidelityFX's sharpness runs 0 to 1.
    Spec { key: "advancedGraphics/fsrSharpen", label: "FSR SHARPEN", kind: float(0.0, 2.0, 0.05), default: "0.200000", bound: Bound::MIN_LIKELY_ZERO, help: [
        "Wie stark das eigene FSR-Hochskalieren des Spiels nachschärft, gegen das weiche Bild, das zeitliches Glätten hinterlässt, wie der Schärferegler eines Fernsehers (wie in RDR2, gleiche Engine, hier nicht gemessen). Gesehen: 0.2. Mit DLSS vermutlich ohne Wirkung, weil dann DLSS vergrößert.",
        "How much the game's own FSR upscaling sharpens, against the softness temporal smoothing leaves, like a TV's sharpness knob (as in RDR2, same engine, not measured here). Seen: 0.2. Likely no effect with DLSS, which does the enlarging then."] },
    // Seen: 1.0 (Series X) and 0.8 (Series S). RDR2's menu (the same engine and key) shows it as a percentage.
    Spec { key: "advancedGraphics/grassLod", label: "GRASS DETAIL", kind: float(0.5, 1.4, 0.1), default: "1.000000", bound: Bound::TITLE, help: [
        "Wie weit und dicht Gras und Unterholz gezeichnet werden und wie fein ihre Schatten sind, wie ein Rasen bis zum Horizont. Wie in RDR2 (gleiche Engine, hier nicht gemessen) ein Prozentwert: 1.0 = 100 % = Standard des Spiels, 0.8 = 80 %. Gesehen: 1.0 (Series X), 0.8 (Series S). Hoch sieht viel besser aus, kostet aber viel Leistung. Senken, wenn es in Wiesen ruckelt.",
        "How far and dense grass and undergrowth are drawn and how fine their shadows are, like a lawn reaching to the horizon. As in RDR2 (same engine, not measured here) a percentage: 1.0 = 100 % = the game's default, 0.8 = 80 %. Seen: 1.0 (Series X), 0.8 (Series S). High looks much better but costs a lot. Lower it if fields stutter."] },
    // Seen: 1.0.
    Spec { key: "advancedGraphics/lodScale", label: "LOD SCALE (DETAIL RANGE)", kind: float(0.75, 1.0, 0.05), default: "1.000000", bound: Bound::TITLE, help: [
        "Die Detailstufe der Geometrie: wie weit entfernte Dinge überhaupt und wie genau sie gezeichnet werden, wie weit ein Fernglas scharf sieht. Wie in RDR2 (gleiche Engine, hier nicht gemessen) ein Prozentwert: 1.0 = 100 % = Standard des Spiels. Gesehen: 1.0. Niedrig lässt Fernes weg, mittlere Werte sind ein guter Kompromiss.",
        "The geometry's level of detail: how far away things are drawn at all and how exactly, like how far binoculars see sharply. As in RDR2 (same engine, not measured here) a percentage: 1.0 = 100 % = the game's default. Seen: 1.0. Low leaves far things out, middle values are a good compromise."] },
    // Seen: as each label's note; each range is half to twice that, the step a quarter of it.
    Spec { key: "advancedGraphics/texLodScale_Global", label: "TEX LOD GLOBAL", kind: float(0.1, 1.0, 0.05), default: "1.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_Mat_High", label: "TEX LOD MATERIAL HIGH", kind: float(0.25, 100.0, 0.25), default: "0.250000", bound: Bound::below_min(1.0), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_Mat_Med", label: "TEX LOD MATERIAL MEDIUM", kind: float(0.5, 100.0, 0.25), default: "0.500000", bound: Bound::below_min(1.0), help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_Mat_Low", label: "TEX LOD MATERIAL LOW", kind: float(1.0, 100.0, 0.25), default: "1.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_Buildings", label: "TEX LOD BUILDINGS", kind: float(1.0, 100.0, 0.25), default: "1.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_Objects", label: "TEX LOD OBJECTS", kind: float(1.0, 100.0, 0.25), default: "1.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_HD", label: "TEX LOD HD", kind: float(1.0, 100.0, 0.25), default: "1.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_OrphanHD", label: "TEX LOD ORPHAN HD", kind: float(1.0, 100.0, 0.25), default: "1.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_LOD", label: "TEX LOD LOD", kind: float(1.0, 100.0, 1.0), default: "2.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_SLOD1", label: "TEX LOD SLOD1", kind: float(1.0, 100.0, 1.0), default: "4.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_SLOD2", label: "TEX LOD SLOD2", kind: float(1.0, 100.0, 1.0), default: "8.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_SLOD3", label: "TEX LOD SLOD3", kind: float(1.0, 100.0, 1.0), default: "16.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    Spec { key: "advancedGraphics/texLodScale_SLOD4", label: "TEX LOD SLOD4", kind: float(1.0, 100.0, 1.0), default: "32.000000", bound: Bound::STEP_OURS, help: TEX_HELP },
    // Seen: 1.0.
    Spec { key: "advancedGraphics/smallCullThreshold", label: "SMALL OBJECT CULLING", kind: float(1.0, 100.0, 0.5), default: "1.000000", bound: Bound::STEP_OURS, help: [
        "Ab welcher Größe kleine Dinge in der Ferne weggelassen werden, wie Kieselsteine, die man aus der Entfernung nicht mehr sieht. Gesehen: 1.0. Welche Richtung mehr weglässt, ist nicht gemessen: in kleinen Schritten probieren.",
        "The size below which small far things are left out, like pebbles you no longer see from afar. Seen: 1.0. Which way leaves out more is not measured: try small steps."] },
    // Seen: 5.
    Spec { key: "advancedGraphics/maxTexUpgradesPerFrame", label: "TEXTURE UPGRADES/FRAME", kind: int(5, 10, 1), default: "5", bound: Bound::STEP_OURS, help: [
        "Wie viele Texturen je Bild schärfer nachgeladen werden, wie viele Kisten ein Lieferant pro Fahrt bringt. Gesehen: 5. Mehr: Dinge werden früher scharf, aber jedes Bild hat mehr Arbeit und kann kurz stocken.",
        "How many textures get their sharper version each frame, like how many boxes a delivery van brings per trip. Seen: 5. More: things get sharp sooner, but each frame has more work and may hitch."] },
    // Seen: 2.
    Spec { key: "advancedGraphics/lensFlaresScreenResDivExponent", label: "LENS FLARE RES DIVIDER", kind: int(0, 8, 1), default: "2", bound: Bound::MIN_LIKELY_ZERO_STEP_OURS, help: [
        "Die Auflösung der Linsenreflexe (Lichtflecken bei Gegenlicht), geteilt durch 2 hoch diesen Wert, wie ein Foto, das in halber Größe gemacht wird. Gesehen: 2. Höher ist gröber und spart Arbeit, 0 ist volle Auflösung.",
        "The resolution of the lens flares (spots of light against the sun), divided by 2 to this power, like a photo taken at half size. Seen: 2. Higher is coarser and saves work, 0 is full resolution."] },
    Spec { key: "advancedGraphics/motionBlur", label: "MOTION BLUR", kind: Kind::Bool, default: "true", bound: Bound::TITLE, help: [
        "Bewegungsunschärfe bei schnellen Bewegungen, wie ein Foto mit langer Belichtung; wie in RDR2 (gleiche Engine, hier nicht gemessen) vermutlich je Objekt, nicht über den ganzen Bildschirm.. Geschmackssache: AUS wirkt schärfer und ruhiger, AN filmischer.",
        "Blur on fast motion, like a photo with a long exposure; as in RDR2 (same engine, not measured here) likely per object, not over the whole screen.. A matter of taste: OFF looks sharper and calmer, ON more like a film."] },
    // Seen: 16.
    Spec { key: "advancedGraphics/motionBlurLimit", label: "MOTION BLUR LIMIT", kind: float(8.0, 32.0, 1.0), default: "16.000000", bound: Bound::STEP_OURS, help: [
        "Die längste Spur der Bewegungsunschärfe, wie die Länge eines Kometenschweifs. Gesehen: 16; Einheit unbekannt. Kleiner ist dezenter. Nur mit BEWEGUNGSUNSCHÄRFE an.",
        "The longest streak of motion blur, like the length of a comet's tail. Seen: 16; unit unknown. Lower is subtler. Only with MOTION BLUR on."] },
    // Seen: 1.0.
    Spec { key: "advancedGraphics/motionBlurScale", label: "MOTION BLUR STRENGTH", kind: float(0.0, 4.0, 0.1), default: "1.000000", bound: Bound::MIN_LIKELY_ZERO_STEP_OURS, help: [
        "Wie stark die Bewegungsunschärfe ist, wie lange ein Kameraverschluss offen bleibt. Gesehen: 1.0. Kleiner ist schwächer, 0 praktisch aus. Nur mit BEWEGUNGSUNSCHÄRFE an.",
        "How strong the motion blur is, like how long a camera shutter stays open. Seen: 1.0. Lower is weaker, 0 nearly off. Only with MOTION BLUR on."] },
    Spec { key: "advancedGraphics/rtLODLightShadows", label: "RT SHADOWS FAR LIGHTS", kind: Kind::Bool, default: "false", bound: Bound::TITLE, help: [
        "Raytracing-Schatten ferner Lichter, etwa Straßenlaternen weiter weg, wie echte Schatten statt gemalter.. Wirkt vermutlich nur mit RAYTRACING an (VIctory-Menü). Kostet Grafikzeit.",
        "Ray-traced shadows of far lights, street lamps further away for instance, like real shadows instead of painted ones.. Likely only with RAY TRACING on (VIctory menu). Costs GPU time."] },
    Spec { key: "advancedGraphics/rtDynamicShadows", label: "RT DYNAMIC SHADOWS", kind: Kind::Bool, default: "true", bound: Bound::TITLE, help: [
        "Raytracing-Schatten bewegter Dinge (Menschen, Autos), wie ein Schatten, der jeder Bewegung folgt.. Wirkt vermutlich nur mit RAYTRACING an (VIctory-Menü). Kostet Grafikzeit.",
        "Ray-traced shadows of moving things (people, cars), like a shadow that follows every move.. Likely only with RAY TRACING on (VIctory menu). Costs GPU time."] },
    // Seen: true (Series X) and false (Series S).
    Spec { key: "advancedGraphics/shadowAlphaTintedShadows", label: "TINTED SHADOWS", kind: Kind::Bool, default: "false", bound: Bound::TITLE, help: [
        "Gefärbte Schatten durchscheinender Flächen, wie farbiges Licht durch ein Kirchenfenster. Gesehen: AN (Series X), AUS (Series S). AUS spart etwas Arbeit.",
        "Tinted shadows of see-through surfaces, like coloured light through a church window. Seen: ON (Series X), OFF (Series S). OFF saves some work."] },
    // Seen: false.
    Spec { key: "advancedGraphics/shadowLongShadows", label: "LONG SHADOWS", kind: Kind::Bool, default: "false", bound: Bound::TITLE, help: [
        "Lange Schatten: Berge, Felsen und Bäume werfen Schatten über große Entfernung, wie am Abend, wenn ein Hügel das ganze Tal verdunkelt. Gesehen: AUS. Wie in RDR2 (gleiche Engine), hier nicht gemessen: ein großer Gewinn an Stimmung. AN ist mit diesem Fork ungetestet und kostet vermutlich Grafikzeit.",
        "Long shadows: mountains, rocks and trees cast shadows over a great distance, like an evening when one hill darkens the whole valley. Seen: OFF. As in RDR2 (same engine), not measured here: a big gain in atmosphere. ON is untested with this fork and likely costs GPU time."] },
    Spec { key: "advancedGraphics/shadowParticleShadows", label: "PARTICLE SHADOWS", kind: Kind::Bool, default: "false", bound: Bound::TITLE, help: [
        "Schatten von Rauch, Staub und Partikeln, wie der Schatten einer Rauchwolke auf dem Boden.. AUS spart etwas Arbeit.",
        "Shadows of smoke, dust and particles, like the shadow of a cloud of smoke on the ground.. OFF saves some work."] },
    Spec { key: "advancedGraphics/sharpenEnabled", label: "SHARPEN", kind: Kind::Bool, default: "true", bound: Bound::TITLE, help: [
        "Das Spiel schärft das fertige Bild nach, gegen das weiche Bild, das zeitliches Glätten hinterlässt, wie der Schärferegler eines Fernsehers (wie in RDR2, gleiche Engine, hier nicht gemessen).. AUS wirkt weicher; mit DLSS kann doppeltes Schärfen helle Kanten geben.",
        "The game sharpens the finished picture, against the softness temporal smoothing leaves, like a TV's sharpness knob (as in RDR2, same engine, not measured here).. OFF looks softer; with DLSS, sharpening twice may give bright edges."] },
    // Seen: 1.0.
    Spec { key: "advancedGraphics/sharpenIntensity", label: "SHARPEN STRENGTH", kind: float(0.0, 4.0, 0.05), default: "1.000000", bound: Bound::TWO_RECORDS, help: [
        "Wie stark das Nachschärfen ist, wie weit man den Schärferegler dreht. Gesehen: 1.0. Zu hoch gibt helle Ränder an Kanten. Nur mit NACHSCHÄRFEN an.",
        "How strong the sharpening is, like how far you turn the sharpness knob. Seen: 1.0. Too high gives bright rims on edges. Only with SHARPEN on."] },
    // Seen: 2.
    Spec { key: "advancedGraphics/ssroSampleCount", label: "SSRO SAMPLES", kind: int(2, 16, 1), default: "2", bound: Bound::STEP_OURS, help: [
        "Wie viele Proben die Bildschirm-Spiegelungen und -Verschattung nehmen, wie mehr Pinselstriche für eine glattere Fläche. Gesehen: 2. Mehr: ruhiger, kostet Grafikzeit.",
        "How many samples the screen-space reflections and shade take, like more brush strokes for a smoother surface. Seen: 2. More: steadier, costs GPU time."] },
    Spec { key: "advancedGraphics/transferQueuesEnabled", label: "TRANSFER QUEUES", kind: Kind::Bool, default: "true", bound: Bound::TITLE, help: [
        "Das Spiel lädt Daten über eigene Kopier-Warteschlangen, wie ein eigener Lieferweg neben der Hauptstraße.. AUS nur zum Testen.",
        "The game loads data through copy queues of its own, like a delivery lane beside the main road.. OFF only for tests."] },
    // Seen: false.
    Spec { key: "advancedGraphics/treeTessellationEnabled", label: "TREE TESSELLATION", kind: Kind::Bool, default: "false", bound: Bound::TITLE, help: [
        "Feiner unterteilte Bäume mit runderen Formen, wie ein Modell aus mehr Bausteinen. Gesehen: AUS. Wie in RDR2 (gleiche Engine), hier nicht gemessen: etwas feinere Bäume für etwa 3 bis 5 % Leistung. AN ist mit diesem Fork ungetestet und kann Bildfehler bringen.",
        "Finer-cut trees with rounder shapes, like a model made of more bricks. Seen: OFF. As in RDR2 (same engine), not measured here: slightly finer trees for about 3 to 5 % of the frame rate. ON is untested with this fork and may break the picture."] },
    // Seen: 0.
    Spec { key: "advancedGraphics/vehicleLodBias", label: "VEHICLE LOD BIAS", kind: float(0.0, 1.0, 0.1), default: "0.000000", bound: Bound::MIN_LIKELY_ZERO, help: [
        "Verschiebt, ab welcher Entfernung Fahrzeuge vereinfacht werden, wie ein Fernglas, das man vor oder zurück stellt. Gesehen: 0. Welche Richtung mehr Detail gibt, ist nicht gemessen: in kleinen Schritten probieren.",
        "Shifts the distance at which vehicles get simpler, like moving a pair of binoculars' focus in or out. Seen: 0. Which way gives more detail is not measured: try small steps."] },
    // Seen: 2 (Series X) and 0 (Series S).
    Spec { key: "advancedGraphics/vehicleHDCount", label: "HD VEHICLES", kind: int(0, 10, 1), default: "0", bound: Bound::MIN_LIKELY_ZERO_STEP_OURS, help: [
        "Wie viele Fahrzeuge zugleich in voller HD-Qualität erscheinen, wie Plätze in der ersten Reihe. Gesehen: 2 (Series X) und 0 (Series S). Mehr braucht Grafikspeicher; bei knappem Speicher senken.",
        "How many vehicles show in full HD quality at once, like seats in the front row. Seen: 2 (Series X) and 0 (Series S). More needs graphics memory; lower it when memory runs short."] },
    // Seen: false.
    Spec { key: "advancedGraphics/volumetricsRaymarchResolutionUnclamped", label: "FULL-RES VOLUMETRICS", kind: Kind::Bool, default: "false", bound: Bound::TITLE, help: [
        "Nebel und Lichtstrahlen ohne Auflösungsgrenze: genaueres Licht durch Wolken und Nebel, wie Sonnenstrahlen durch Dunst in voller Schärfe. Gesehen: AUS. Wie in RDR2 (gleiche Engine), hier nicht gemessen: dort praktisch ohne Leistungskosten. Hier ungetestet.",
        "Fog and light shafts without a resolution cap: more exact light through clouds and fog, like sunbeams through haze at full sharpness. Seen: OFF. As in RDR2 (same engine), not measured here: nearly free there. Untested here."] },
    // Seen: 512 by 256.
    Spec { key: "advancedGraphics/waterReflectionResX", label: "WATER REFLECTION WIDTH", kind: int(0, 4096, 128), default: "1024", bound: Bound::MIN_LIKELY_ZERO_STEP_OURS, help: [
        "Breite der Wasserspiegelung in Pixeln, wie die Auflösung eines Spiegels. Gesehen: 512. Wie in RDR2 (gleiche Engine), hier nicht gemessen: mittel sieht gut aus, hoch kostet viel bei kaum sichtbarem Unterschied, weil Wasser meist bewegt ist.",
        "Width of the water reflection in pixels, like a mirror's resolution. Seen: 512. As in RDR2 (same engine), not measured here: medium looks good, high costs a lot for a barely visible difference, since water is mostly moving."] },
    Spec { key: "advancedGraphics/waterReflectionResY", label: "WATER REFLECTION HEIGHT", kind: int(0, 4096, 64), default: "512", bound: Bound::MIN_LIKELY_ZERO_STEP_OURS, help: [
        "Höhe der Wasserspiegelung in Pixeln, wie die Auflösung eines Spiegels. Gesehen: 256. Wie in RDR2 (gleiche Engine), hier nicht gemessen: mittel sieht gut aus, hoch kostet viel bei kaum sichtbarem Unterschied, weil Wasser meist bewegt ist.",
        "Height of the water reflection in pixels, like a mirror's resolution. Seen: 256. As in RDR2 (same engine), not measured here: medium looks good, high costs a lot for a barely visible difference, since water is mostly moving."] },
    Spec { key: "advancedGraphics/waterReflectionSSR", label: "WATER SCREEN REFLECTIONS", kind: Kind::Bool, default: "true", bound: Bound::TITLE, help: [
        "Zusätzliche Spiegelungen aus dem fertigen Bild auf dem Wasser, wie ein See, der das Ufer spiegelt.. Wie in RDR2 (gleiche Engine), hier nicht gemessen: auf bewegtem Wasser kaum zu sehen. AUS spart etwas Arbeit.",
        "Extra reflections from the finished picture on the water, like a lake mirroring its shore.. As in RDR2 (same engine), not measured here: hardly visible on moving water. OFF saves some work."] },
    // Seen: 0 in both.
    Spec { key: "advancedGraphics/worldHeightShadowQuality", label: "TERRAIN SHADOWS", kind: float(0.0, 1.0, 0.1), default: "0.000000", bound: Bound::MIN_LIKELY_ZERO, help: [
        "Qualität großer Geländeschatten, etwa von Hügeln, wie der Schatten eines Berges im Tal. Gesehen: 0 auf beiden Konsolen. Höher kostet Grafikzeit.",
        "Quality of large terrain shadows, from hills for instance, like a mountain's shadow over the valley. Seen: 0 on both consoles. Higher costs GPU time."] },
    Spec { key: "advancedGraphics/mapMSAA", label: "MAP ANTIALIASING", kind: Kind::Bool, default: "false", bound: Bound::TITLE, help: [
        "Glattere Kanten auf der Karte im Pausenmenü (angenommen), wie eine Landkarte in besserem Druck.. Kostet vermutlich wenig.",
        "Smoother edges on the pause menu's map (assumed), like a map in a better print.. Likely costs little."] },
    // Seen: false.
    Spec { key: "advancedGraphics/vrsEnabled", label: "VARIABLE RATE SHADING", kind: Kind::Bool, default: "false", bound: Bound::TITLE, help: [
        "Färbt unwichtige Bildteile gröber, um Zeit zu sparen, wie ein Maler, der den Hintergrund mit breitem Pinsel malt. Gesehen: AUS. AN ist mit diesem Fork ungetestet.",
        "Shades less important parts of the picture coarser to save time, like a painter doing the background with a broad brush. Seen: OFF. ON is untested with this fork."] },
    // Seen: 0 (Series X) and -1.5 (Series S).
    Spec { key: "advancedGraphics/manualMipBias", label: "TEXTURE MIP BIAS", kind: float(-10.0, 10.0, 0.1), default: "0.000000", bound: Bound::TITLE, help: [
        "Verschiebt, welche Schärfestufe Texturen nutzen: negativ schärfer, aber mehr Flimmern, positiv weicher, wie eine Lesebrille stärker oder schwächer. Gesehen: 0 (Series X) und -1.5 (Series S).",
        "Shifts which sharpness step textures use: negative is sharper but shimmers more, positive softer, like stronger or weaker reading glasses. Seen: 0 (Series X) and -1.5 (Series S)."] },
    // Seen: 30.
    Spec { key: "video/frameRateLimit", label: "FRAME RATE LIMIT (GAME)", kind: int(0, 144, 30), default: "0", bound: Bound::MIN_LIKELY_ZERO_STEP_OURS, help: FPS_HELP },
    Spec { key: "audio/lowFrequencySoundUpdate", label: "LOW-RATE SOUND UPDATE", kind: Kind::Bool, default: "false", bound: Bound::TITLE, help: [
        "Der Ton wird seltener neu berechnet, wie ein Radio, das seltener nachstimmt: etwas weniger Prozessorarbeit, vielleicht ungenauerer Ton.. Nur bei knappem Prozessor einschalten.",
        "Sound is worked out less often, like a radio that retunes less often: a little less CPU work, maybe less exact sound.. Turn it on only when the CPU is short."] },
];

/// The option of `key`, if the menu offers it.
pub fn spec(key: &str) -> Option<&'static Spec> {
    SPECS.iter().find(|s| s.key == key)
}

/// The title's quality levels (its settings' enum of six: 0 to 5), as the menu names them; the
/// file holds the number.
pub const LEVELS: [&str; 6] = ["LOW", "MEDIUM", "HIGH", "ULTRA", "CUSTOM", "SPECIAL"];

/// A quality setting the title has but its `settings.xml` does not hold (GAME SETTINGS, ADVANCED):
/// its path, its line in the menu, the title's default and the levels its own limits allow
/// (`max` None: none given), whether its name is only guessed (its hash matches a likely name),
/// and its note in German and English. Numbers only, as the title gives them.
pub struct Advanced {
    pub key: &'static str,
    pub label: &'static str,
    pub default: u8,
    pub min: u8,
    pub max: Option<u8>,
    pub guessed: bool,
    pub help: [&'static str; 2],
}

impl Advanced {
    /// The levels offered: the title's own range, then CUSTOM and SPECIAL (4, 5) where it stops
    /// below them, which exist in its enum but are no option's maximum; all six where it gives none.
    pub fn levels(&self) -> Vec<u8> {
        let mut out: Vec<u8> = (self.min..=self.max.unwrap_or(5)).collect();
        for extra in [4, 5] {
            if !out.contains(&extra) {
                out.push(extra);
            }
        }
        out
    }
}

const fn adv(key: &'static str, label: &'static str, default: u8, min: u8, max: u8, help: [&'static str; 2]) -> Advanced {
    Advanced { key, label, default, min, max: Some(max), guessed: false, help }
}
const fn guessed(key: &'static str, label: &'static str, default: u8, min: u8, max: Option<u8>, help: [&'static str; 2]) -> Advanced {
    Advanced { key, label, default, min, max, guessed: true, help }
}

/// Every ADVANCED setting, in the title's order: only those with a name (the rest of its quality
/// settings are known by their hash only and left out; so is `ai/motion`, a guess whose meaning is
/// open). The six guessed names say so in the menu.
#[rustfmt::skip]
pub const ADVANCED: &[Advanced] = &[
    guessed("graphics/ambientLightingQuality", "AMBIENT LIGHTING", 1, 0, Some(3), ["Qualität des Umgebungslichts in Schatten und Räumen.", "Quality of the ambient light in shade and rooms."]),
    guessed("graphics/directionalShadowQuality", "SUN SHADOWS", 0, 0, Some(3), ["Qualität der Schatten von Sonne und Mond.", "Quality of the shadows of sun and moon."]),
    adv("graphics/globalIlluminationQuality", "GLOBAL ILLUMINATION", 0, 0, 3, ["Wie Licht von Flächen weiter in den Raum strahlt.", "How light bounces on from surfaces into the room."]),
    adv("graphics/hairQuality", "HAIR", 0, 0, 3, ["Darstellung von Haaren.", "How hair is drawn."]),
    adv("graphics/lightingQuality", "LIGHTING", 0, 0, 3, ["Qualität der Beleuchtung im Ganzen.", "Quality of the lighting as a whole."]),
    adv("graphics/localShadowQuality", "LOCAL SHADOWS", 0, 0, 3, ["Schatten von Lampen und anderen nahen Lichtern.", "Shadows of lamps and other near lights."]),
    adv("graphics/mirrorQuality", "MIRRORS", 0, 0, 3, ["Qualität von Spiegeln.", "Quality of mirrors."]),
    adv("graphics/particleQuality", "PARTICLES", 0, 0, 3, ["Rauch, Funken, Staub und ähnliche Teilchen.", "Smoke, sparks, dust and such particles."]),
    adv("graphics/reflectionQuality", "REFLECTIONS", 0, 0, 3, ["Qualität von Spiegelungen.", "Quality of reflections."]),
    adv("graphics/taa", "TAA (EDGE SMOOTHING)", 1, 0, 2, ["Kantenglättung über mehrere Bilder (TAA).", "Edge smoothing over several frames (TAA)."]),
    adv("graphics/tessellation", "TESSELLATION", 0, 0, 3, ["Feiner unterteilte Formen.", "Finer-cut shapes."]),
    adv("graphics/textureQuality", "TEXTURE QUALITY", 0, 0, 3, ["Schärfe der Texturen; höher braucht mehr Grafikspeicher.", "Sharpness of textures; higher needs more graphics memory."]),
    adv("graphics/volumetricsQuality", "VOLUMETRICS", 0, 0, 3, ["Nebel, Dunst und Lichtstrahlen in der Luft.", "Fog, haze and light shafts in the air."]),
    adv("graphics/waterQuality", "WATER", 0, 0, 2, ["Qualität des Wassers im Ganzen.", "Quality of the water as a whole."]),
    adv("advancedGraphics/decalQuality", "DECALS", 2, 0, 3, ["Aufkleber, Schmutz und Spuren auf Flächen.", "Decals, dirt and marks on surfaces."]),
    adv("advancedGraphics/furDisplayQuality", "FUR", 1, 1, 2, ["Darstellung von Fell.", "How fur is drawn."]),
    guessed("advancedGraphics/hairSimulationQuality", "HAIR SIMULATION", 0, 0, Some(3), ["Wie genau sich Haare bewegen.", "How exactly hair moves."]),
    adv("advancedGraphics/textureStreamingQuality", "TEXTURE STREAMING", 3, 0, 3, ["Wie Texturen nachgeladen werden.", "How textures are streamed in."]),
    adv("advancedGraphics/particleLightingQuality", "PARTICLE LIGHTING", 0, 0, 3, ["Wie Teilchen von Licht beleuchtet werden.", "How particles are lit."]),
    adv("advancedGraphics/scatteringVolumeQuality", "LIGHT SCATTERING", 1, 0, 3, ["Streuung des Lichts in der Luft.", "Scattering of light in the air."]),
    adv("advancedGraphics/shadowGrassShadows", "GRASS SHADOWS", 1, 0, 2, ["Schatten von Gras.", "Shadows of grass."]),
    adv("advancedGraphics/shadowSoftShadows", "SOFT SHADOWS", 0, 0, 3, ["Weiche Schattenränder.", "Soft shadow edges."]),
    guessed("advancedGraphics/terrainQuality", "TERRAIN", 0, 0, Some(3), ["Qualität des Geländes.", "Quality of the terrain."]),
    adv("advancedGraphics/terrainShadowQuality", "TERRAIN SHADOW QUALITY", 1, 0, 3, ["Schatten des Geländes.", "Shadows of the terrain."]),
    adv("advancedGraphics/treeQuality", "TREES", 0, 0, 3, ["Qualität der Bäume.", "Quality of the trees."]),
    guessed("advancedGraphics/imposterQuality", "IMPOSTERS (FAR OBJECTS)", 1, 0, None, ["Flache Ersatzbilder für ferne Dinge; das Programm nennt keine Grenzen.", "Flat stand-ins for far things; the program gives no limits."]),
    adv("advancedGraphics/volumetricsLightingQuality", "VOLUMETRIC LIGHTING", 1, 0, 3, ["Licht in Nebel und Dunst.", "Light in fog and haze."]),
    adv("advancedGraphics/volumetricsRaymarchQuality", "VOLUMETRIC RAYMARCH", 1, 0, 3, ["Wie genau Nebel und Dunst berechnet werden.", "How exactly fog and haze are worked out."]),
    adv("advancedGraphics/waterLightingQuality", "WATER LIGHTING", 0, 0, 3, ["Beleuchtung des Wassers.", "Lighting of the water."]),
    adv("advancedGraphics/waterReflectionQuality", "WATER REFLECTIONS", 1, 0, 2, ["Spiegelungen auf dem Wasser.", "Reflections on the water."]),
    adv("advancedGraphics/waterRefractionQuality", "WATER REFRACTION", 1, 0, 2, ["Lichtbrechung im Wasser.", "Refraction in the water."]),
    adv("advancedGraphics/waterSimulationQuality", "WATER SIMULATION", 2, 0, 3, ["Wie genau sich Wasser bewegt.", "How exactly water moves."]),
    guessed("advancedGraphics/waterTessellationQuality", "WATER TESSELLATION", 2, 0, Some(2), ["Feiner unterteilte Wasserfläche.", "Finer-cut water surface."]),
    adv("population/pedDensity", "PEOPLE DENSITY", 2, 0, 3, ["Wie viele Menschen unterwegs sind; mehr braucht Prozessor.", "How many people are about; more costs CPU."]),
    adv("population/vehicleDensity", "TRAFFIC DENSITY", 2, 0, 3, ["Wie viele Fahrzeuge unterwegs sind; mehr braucht Prozessor.", "How many vehicles are about; more costs CPU."]),
    adv("physics/quality", "PHYSICS", 2, 0, 3, ["Genauigkeit der Physik.", "Accuracy of the physics."]),
];

/// The ADVANCED setting of `key`, if the menu offers it.
pub fn advanced(key: &str) -> Option<&'static Advanced> {
    ADVANCED.iter().find(|a| a.key == key)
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

    /// The line end the file uses.
    fn eol(&self) -> &'static str {
        if self.text.contains("\r\n") { "\r\n" } else { "\n" }
    }

    /// The whitespace from the start of the line `at` is on to `at`, if that is all there is.
    fn indent_before(&self, at: usize) -> Option<&str> {
        let line = self.text[..at].rfind('\n').map_or(0, |i| i + 1);
        let indent = &self.text[line..at];
        indent.chars().all(|c| c == ' ' || c == '\t').then_some(indent)
    }

    /// Adds `<name value="value" />` for `key` (`group/name`, a group under the root) at the end
    /// of its group, on a line of its own with its siblings' indent, written as the file writes
    /// its values; a group the file lacks is added before the root closes. Every other byte stays
    /// as it was. False: the key is there already, its value would end the attribute, or the file
    /// is not laid out a line per element there.
    pub fn insert(&mut self, key: &str, value: &str) -> bool {
        let Some((group, name)) = key.split_once('/').filter(|(g, n)| !g.is_empty() && !n.contains('/')) else { return false };
        if value.contains(['"', '<', '>', '&']) || self.get(key).is_some() {
            return false;
        }
        let eol = self.eol();
        let tail = if self.text.contains("\" />") || !self.text.contains("\"/>") { " />" } else { "/>" };
        let close = format!("</{group}>");
        let sibling = self.values.iter().find(|(k, _)| k.split_once('/').is_some_and(|(g, _)| g == group));
        let (at, added) = match (self.text.find(&close), sibling) {
            (Some(at), Some((_, range))) => {
                let Some(group_indent) = self.indent_before(at) else { return false };
                let start = self.text[..range.start].rfind('<').unwrap_or(range.start);
                let child = self.indent_before(start).map_or_else(|| format!("{group_indent}  "), str::to_owned);
                (at - group_indent.len(), format!("{child}<{name} value=\"{value}\"{tail}{eol}"))
            }
            (Some(_), None) => return false,
            (None, _) => {
                let Some(at) = self.text.rfind(&format!("</{ROOT}>")) else { return false };
                let Some(root_indent) = self.indent_before(at) else { return false };
                let one = self.values.first().map_or("  ".to_owned(), |(k, range)| {
                    let start = self.text[..range.start].rfind('<').unwrap_or(range.start);
                    let depth = k.matches('/').count() + 1;
                    let indent = self.indent_before(start).unwrap_or("  ");
                    indent[..indent.len() / depth].to_owned()
                });
                let i = format!("{root_indent}{one}");
                (at - root_indent.len(), format!("{i}<{group}>{eol}{i}{one}<{name} value=\"{value}\"{tail}{eol}{i}</{group}>{eol}"))
            }
        };
        let mut text = std::mem::take(&mut self.text);
        text.insert_str(at, &added);
        match Doc::parse(text) {
            Ok(doc) => {
                *self = doc;
                true
            }
            Err(_) => false,
        }
    }

    /// Takes the line of `key`'s element out (`<name value="..." />` alone on its line), and its
    /// group's lines with it when that leaves the group empty and `key` is an ADVANCED setting's
    /// (a group [`Doc::insert`] may have added). Every other byte stays as it was. False: no such
    /// line.
    pub fn remove(&mut self, key: &str) -> bool {
        let Some((_, range)) = self.values.iter().find(|(k, _)| k == key).cloned() else { return false };
        let Some(start) = self.text[..range.start].rfind('<') else { return false };
        let Some(end) = self.text[range.end..].find('>').map(|i| range.end + i + 1) else { return false };
        let Some(indent) = self.indent_before(start).map(str::len) else { return false };
        let eol = self.eol();
        if !self.text[end..].starts_with(eol) {
            return false;
        }
        let mut text = std::mem::take(&mut self.text);
        text.replace_range(start - indent..end + eol.len(), "");
        if let Some((group, _)) = key.split_once('/').filter(|_| advanced(key).is_some()) {
            let open = format!("<{group}>{eol}");
            let close = format!("</{group}>{eol}");
            if let Some(o) = text.find(&open)
                && let Some(c) = text[o + open.len()..].find(&close).map(|c| o + open.len() + c)
                && text[o + open.len()..c].chars().all(|ch| ch == ' ' || ch == '\t')
            {
                let line = text[..o].rfind('\n').map_or(0, |i| i + 1);
                if text[line..o].chars().all(|ch| ch == ' ' || ch == '\t') {
                    text.replace_range(line..c + close.len(), "");
                }
            }
        }
        match Doc::parse(text) {
            Ok(doc) => {
                *self = doc;
                true
            }
            Err(_) => false,
        }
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
    /// The note for it, in English within the menu's 60 columns; the menu shows it in the
    /// language picked (F1 LANGUAGE / SPRACHE, `host::menu::i18n`).
    pub fn say(self, kind: Kind) -> String {
        match self {
            Reject::Empty => "EMPTY: TYPE DIGITS".to_owned(),
            Reject::Comma => "NO COMMA, USE A POINT".to_owned(),
            Reject::TwoPoints => "ONLY ONE POINT".to_owned(),
            Reject::PointInWhole => "WHOLE NUMBER, NO POINT".to_owned(),
            Reject::Minus => "NO MINUS HERE".to_owned(),
            Reject::NotANumber => "NOT A NUMBER".to_owned(),
            Reject::TooManyDecimals => "AT MOST 6 DECIMALS".to_owned(),
            Reject::TooLong => "TOO LONG".to_owned(),
            Reject::OutOfRange => match kind.range() {
                Some((min, max)) => format!("ONLY {min} TO {max}"),
                None => "ONLY TRUE, FALSE".to_owned(),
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
            } else if spec(k).is_some() || advanced(k).is_some() {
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
/// value; an ADVANCED setting, which the file lacks, is added ([`Doc::insert`]) when its level is
/// one the menu offers. The number of values changed.
pub fn apply(doc: &mut Doc, values: &[(String, String)]) -> usize {
    let mut changed = 0;
    for (key, value) in values {
        if let Some(a) = advanced(key) {
            let level = value.parse::<u8>().ok().filter(|l| a.levels().contains(l));
            if level.is_none() || doc.get(key) == Some(value.as_str()) {
                continue;
            }
            if (doc.get(key).is_some() && doc.set(key, value)) || doc.insert(key, value) {
                changed += 1;
            }
            continue;
        }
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

    /// An ADVANCED setting goes at the end of its group, with its siblings' indent and the file's
    /// line ends and form; a group the file lacks is added before the root closes. Taken out again,
    /// the file is the same, byte for byte.
    #[test]
    fn advanced_settings_are_inserted_in_their_group_and_removed_again() {
        let mut doc = Doc::parse(FILE.to_owned()).unwrap();
        assert!(doc.insert("graphics/textureQuality", "3"));
        assert!(doc.text().contains("    <gamma value=\"15\" />\r\n    <textureQuality value=\"3\" />\r\n  </graphics>\r\n"), "{}", doc.text());
        assert_eq!(doc.get("graphics/textureQuality"), Some("3"));
        assert!(doc.insert("population/pedDensity", "1"));
        assert!(doc.text().ends_with("  <videoCardDescription>Xbox Series X</videoCardDescription>\r\n  <population>\r\n    <pedDensity value=\"1\" />\r\n  </population>\r\n</rage__fwSystemSettingsCollection>\r\n"), "{}", doc.text());
        // Not twice, not a value that would end the attribute.
        assert!(!doc.insert("graphics/textureQuality", "2") && !doc.insert("graphics/taa", "1\""));
        assert!(doc.remove("graphics/textureQuality") && doc.remove("population/pedDensity"));
        assert_eq!(doc.text(), FILE);
        assert!(!doc.remove("graphics/textureQuality"));
        // Every ADVANCED setting: a name and group, levels in the enum, its default among them.
        for (i, a) in ADVANCED.iter().enumerate() {
            assert!(a.key.split_once('/').is_some_and(|(g, n)| ["graphics", "advancedGraphics", "population", "physics"].contains(&g) && !n.is_empty()), "{}", a.key);
            assert!(spec(a.key).is_none() && ADVANCED[..i].iter().all(|o| o.key != a.key), "{}", a.key);
            assert!(a.label.len() <= 24 && a.levels().contains(&a.default) && a.levels().iter().all(|l| usize::from(*l) < LEVELS.len()), "{}", a.key);
        }
        assert_eq!(ADVANCED.iter().filter(|a| a.guessed).count(), 6);
        assert_eq!(advanced("graphics/waterQuality").unwrap().levels(), [0, 1, 2, 4, 5]);
        assert_eq!(advanced("advancedGraphics/imposterQuality").unwrap().levels(), [0, 1, 2, 3, 4, 5]);
        assert_eq!(LEVELS, ["LOW", "MEDIUM", "HIGH", "ULTRA", "CUSTOM", "SPECIAL"]);
    }

    /// PERSISTENT keeps ADVANCED settings too, and puts one the file lacks back in at the start.
    #[test]
    fn kept_advanced_settings_are_added_at_the_start() {
        let mut doc = Doc::parse(FILE.to_owned()).unwrap();
        let kept = [("graphics/textureQuality".to_owned(), "3".to_owned()), ("graphics/taa".to_owned(), "9".to_owned())];
        assert_eq!(apply(&mut doc, &kept), 1);
        assert_eq!(doc.get("graphics/textureQuality"), Some("3"));
        assert!(doc.get("graphics/taa").is_none());
        assert_eq!(apply(&mut doc, &kept), 0);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join(KEPT);
        std::fs::write(&path, "PERSISTENT=1\r\ngraphics/textureQuality=3\r\nvideo/uiOverlay=true\r\n").unwrap();
        assert_eq!(Kept::read(&path).values, [("graphics/textureQuality".to_owned(), "3".to_owned())]);
    }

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
        assert_eq!(Reject::OutOfRange.say(DECIMAL), "ONLY -2 TO 1");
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

    /// The ranges are the title's own (`Bound`): a few pinned here; every default is a value of its
    /// range, written as the file writes it; where the title's default lies below its minimum the
    /// range starts at the default and says so.
    #[test]
    fn ranges_and_defaults_are_the_titles() {
        let k = |key: &str| spec(key).expect(key).kind;
        assert_eq!(k("advancedGraphics/lodScale"), float(0.75, 1.0, 0.05));
        assert_eq!(k("advancedGraphics/grassLod"), float(0.5, 1.4, 0.1));
        assert_eq!(k("advancedGraphics/vehicleLodBias").range(), Some((0.0, 1.0)));
        assert_eq!(k("advancedGraphics/vehicleHDCount").range(), Some((0.0, 10.0)));
        assert_eq!(k("advancedGraphics/waterReflectionResX").range(), Some((0.0, 4096.0)));
        assert_eq!(k("graphics/desiredFPS"), int(30, 500, 10));
        assert_eq!(k("video/frameRateLimit").range(), Some((0.0, 144.0)));
        assert_eq!(k("advancedGraphics/fsrSharpen").range(), Some((0.0, 2.0)));
        assert_eq!(k("advancedGraphics/sharpenIntensity").range(), Some((0.0, 4.0)));
        assert_eq!(k("advancedGraphics/motionBlurLimit").range(), Some((8.0, 32.0)));
        assert_eq!(k("advancedGraphics/manualMipBias"), float(-10.0, 10.0, 0.1));
        assert_eq!(k("graphics/hdrPeakBrightness"), int(300, 10000, 100));
        assert_eq!(k("graphics/gamma"), int(0, 30, 1));
        assert_eq!(k("advancedGraphics/texLodScale_SLOD4").range(), Some((1.0, 100.0)));
        let high = spec("advancedGraphics/texLodScale_Mat_High").unwrap();
        assert_eq!((high.kind.range(), high.default, high.bound.title_min), (Some((0.25, 100.0)), "0.250000", Some(1.0)));
        assert!(!spec("advancedGraphics/decorationResolutionShift").unwrap().bound.known);
        for s in SPECS {
            assert!(valid(s.kind, s.default), "{}: {}", s.key, s.default);
            if let Some(min) = s.bound.title_min {
                assert!(s.kind.range().is_some_and(|(lo, _)| lo < min) && s.default.parse::<f64>().unwrap() < min, "{}", s.key);
            }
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
                ("advancedGraphics/lodScale".into(), "0.800000".into()),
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
        let want = FILE.replace("<lodScale value=\"1.000000\"", "<lodScale value=\"0.800000\"");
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
        let mut kept = Kept { on: true, values: vec![("advancedGraphics/lodScale".into(), "0.800000".into())] };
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
