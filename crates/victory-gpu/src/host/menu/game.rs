//! GAME SETTINGS (F1): the game's own options from its `settings.xml` (`crate::game_settings`),
//! each a line: a switch changes with Left/Right or Enter; a number has a slider that
//! Left/Right moves by its step, and Enter opens an input for a value typed (digits, a leading
//! minus where the value may be negative, one point in a decimal; a comma is refused, not read
//! as a point). SAVE writes the changed values into the file (the game reads it at its next
//! start); PERSISTENT keeps them and has the launcher write them again at every start
//! (`game_settings::start`), since the game writes the whole file when its own settings are
//! saved. Changes not saved are dropped on leaving (a second Esc or Enter on BACK).
//!
//! ADVANCED, after the file's options: the title's quality settings its file does not hold
//! (`game_settings::ADVANCED`), as named levels. One not in the file shows the title's default;
//! SAVE adds only those changed, each in its group, as the file writes values; RESET ADVANCED takes
//! every one out again. Whether the title reads them from the file is not tested.
//!
//! VIEW, at the top, before the file's options: our own settings for the title's view
//! (`crate::view_fx`): FIELD OF VIEW (a factor: a slider, and Enter types one, as a decimal
//! above), LENS FLARES, VIGNETTE and DEPTH OF FIELD (on or off). They are not the file's: each
//! change is saved at once into the settings file (`VICTORY_FOV`, `VICTORY_LENS_FLARE`,
//! `VICTORY_VIGNETTE`, `VICTORY_DOF`), as the main page saves, and the first three work at once,
//! through hooks in the title's code (`victory_hle::viewhook`); the depth of field, which the
//! title decides once, at the next start (NEXT START until then). SAVE and BACK do not touch
//! them. A line whose hook is not in says so (NOT ACTIVE, MISSING) instead of seeming to work.
//! UNLOCK HIDDEN SETTINGS (on or off, `VICTORY_HIDDEN_SETTINGS`) is the third: it shows the game's
//! own first-person rows its console build hides (`victory_hle::hiddenrows`), in the game's menu
//! from the next time that lists them; their values are the game's, saved by the game. SHOW MENU
//! NAMES, under it, closes the box for a list of those rows' names at the right edge
//! (`super::names`), the game's menu usable beside it, F1 back; with the rows off or not found it
//! only says so (a list of rows the game's menu does not have would mislead).
//! WEATHER FIX (on or off, `VICTORY_WEATHER_FIX`), under them: the weather's season follows the
//! story (`victory_hle::weatherfix`, after VI-Patch's PS5 "Weather fix"), live, saved at once.
//! MANUAL WEATHER, under it: Left/Right pick one of the game's weathers (or GAME DECIDES), Enter
//! asks for it (`victory_hle::weatherpick`, the way a mission's script asks), not saved; WEATHER
//! CHANGE how it comes (at once, or over 10, 30, 60 seconds), saved as a preference.
//! The settings.xml missing, the page still opens for them, and SAVE says why it cannot.

use std::path::PathBuf;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_BACK, VK_DECIMAL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_RETURN, VK_RIGHT,
    VK_SUBTRACT, VK_UP,
};

use super::i18n::{self, Lang, tr};
use crate::game_settings::{self as gs, Advanced, Doc, Kept, Kind, Spec};
use crate::view_fx::{self as vfx, State};

/// Our own lines at the top (VIEW), before the file's options.
const FOV: usize = 0;
const LENS: usize = 1;
const VIGNETTE: usize = 2;
const DOF: usize = 3;
const HIDDEN: usize = 4;
const NAMES: usize = 5;
const WEATHER: usize = 6;
const MANUAL: usize = 7;
const CHANGE: usize = 8;
pub(super) const OWN: usize = 9;
const FOV_LABEL: &str = "FIELD OF VIEW (FOV)";
const LENS_LABEL: &str = "LENS FLARES";
const VIGNETTE_LABEL: &str = "VIGNETTE";
const DOF_LABEL: &str = "DEPTH OF FIELD (DOF)";
const HIDDEN_LABEL: &str = "UNLOCK HIDDEN SETTINGS";
const NAMES_LABEL: &str = "SHOW MENU NAMES";
const WEATHER_LABEL: &str = "WEATHER FIX";
const MANUAL_LABEL: &str = "MANUAL WEATHER";
const CHANGE_LABEL: &str = "WEATHER CHANGE";
/// MANUAL WEATHER's choices: GAME DECIDES, then `view_fx::WEATHERS` in its order, named after
/// what the game's data gives each (see there).
const WEATHER_NAMES: [&str; 21] = [
    "GAME DECIDES", "CLOUDLESS", "CLEAR", "SUNNY", "SCATTERED CLOUDS", "MIXED CLOUDS", "CLOUDY",
    "OVERCAST", "HAZY AND HOT", "MISTY", "FOG", "DENSE FOG", "SEA FOG", "DRIZZLE", "SHOWERS", "RAIN",
    "HEAVY RAIN", "DRY THUNDER", "THUNDERSTORM", "TROPICAL STORM", "HURRICANE",
];
/// WEATHER CHANGE's choices, as `view_fx::WEATHER_CHANGES`.
const CHANGE_NAMES: [&str; 4] = ["AT ONCE", "OVER 10 SECONDS", "OVER 30 SECONDS", "OVER 60 SECONDS"];
/// Said after MANUAL WEATHER's Left/Right, and after its Enter.
const MANUAL_PICKED: &str = "ENTER ASKS THE GAME FOR IT";
const MANUAL_ASKED: &str = "ASKED: APPLIES WHEN THE GAME RUNS";
const MANUAL_NOT_ACTIVE: &str = "NOT ACTIVE: NOTHING CHANGES IN THE GAME";
const CHANGE_SAVED: &str = "SAVED, FOR THE NEXT WEATHER ASKED";
/// Said after each change of them.
const OWN_SAVED: &str = "SAVED, APPLIES AT ONCE";
const OWN_NOT_SAVED: &str = "APPLIES AT ONCE, BUT COULD NOT SAVE THE SETTINGS FILE";
/// Said after a change of the depth of field, which the title decides at its start.
const DOF_SAVED: &str = "SAVED, APPLIES AT THE NEXT START";
const DOF_NOT_SAVED: &str = "COULD NOT SAVE: NOT FOR THE NEXT START";
/// The depth of field's mark while what is asked waits for the next start.
const NEXT_START: &str = " NEXT START";
#[rustfmt::skip]
const HELP_VIGNETTE: [&str; 2] = [
    "Die Vignette dunkelt die Bildecken ab, wie ein altes Objektiv, das am Rand weniger Licht durchlässt. AUS: jede Vignette des Spiels hat jedes Bild die Stärke 0, egal woher: Wetter, Tageszeit, Effekte wie Drogen oder Nachtsicht, wohl auch Zielen und schnelles Fahren (nicht im Spiel geprüft). Die drei Spielregler mit Standard 5 (wohl Visuelle Effekte) ändern nur Effekt-Vignetten, bei AUS also nichts daran. Bleibt: der dunkle Verlauf oben und unten. Wirkt sofort.",
    "The vignette darkens the corners, like an old lens that lets less light through at its edge. OFF: every vignette of the game has the strength 0 every frame, whatever asked for it: weather, time of day, effects such as drugs or night vision, likely aiming and fast driving too (not tried in the game). The game's three sliders of default 5 (likely Visual Effects) scale only effect vignettes: with OFF, nothing there. Kept: the dark gradient at top and bottom. Applies at once."];
#[rustfmt::skip]
const HELP_DOF: [&str; 2] = [
    "Tiefenunschärfe zeichnet Nahes oder Fernes weich, wie eine Kamera, die nur auf eine Entfernung scharf stellt. AUS: das Spiel richtet sie beim Start als keine ein, so wie wenn ihr Aufbau scheitert: alles bleibt scharf, auch in Zwischensequenzen und im Zielfernrohr, soweit sie diese nutzen (nicht im Spiel geprüft), gewollte Unschärfe dort also auch. Kann etwas Grafikleistung sparen (nicht gemessen). Wirkt erst beim nächsten Start, bis dahin steht NÄCHSTER START dahinter.",
    "Depth of field draws near or far things soft, like a camera that is sharp at one distance only. OFF: the game sets it up as none at its start, as when its setup fails: everything stays sharp, cutscenes and scopes too as far as they use it (not tried in the game), so the blur meant there is gone as well. May save a little graphics work (not measured). Applies at the next start only; until then the line says NEXT START."];
pub(super) const ABOUT_VIGNETTE: [&str; 3] = [
    "OFF: EVERY VIGNETTE (DARK CORNERS) OF THE GAME AT STRENGTH",
    "0, EVERY FRAME, WHATEVER ASKED FOR IT. ON: AS THE GAME HAS",
    "IT. APPLIES AT ONCE AND IS SAVED.",
];
pub(super) const ABOUT_DOF: [&str; 3] = [
    "OFF: THE GAME SETS UP NO DEPTH OF FIELD, CUTSCENES AND",
    "SCOPES TOO. ON: AS THE GAME HAS IT. SAVED AT ONCE, APPLIES",
    "AT THE NEXT START.",
];
/// Said after the hidden rows are switched: the game lists its rows when its menu opens.
const HIDDEN_SAVED: &str = "SAVED, APPLIES WHEN THE GAME'S MENU OPENS NEXT";
/// Said instead while the rows were not found (the line says NOT ACTIVE): the switch is kept,
/// and nothing of the game is changed, so no word of its menu.
const HIDDEN_SAVED_NOT_ACTIVE: &str = "SAVED, BUT NOT ACTIVE: NOTHING CHANGES IN THE GAME";
#[rustfmt::skip]
const HELP_FOV: [&str; 2] = [
    "Wie weit die Kamera sieht, als Faktor: 1 ist das Spiel selbst, über 1 zeigt mehr Umgebung (wie ein Weitwinkelobjektiv), unter 1 weniger (wie ein leichtes Tele). 0.70 bis 1.50, mit Punkt tippen. Wirkt sofort auf jede Kamera mit der Bildform der Ausgabe, auch Ego-Sicht und Zwischensequenzen. Sehr weit: Ränder verzerren, entfernte Dinge können später nachladen (nicht gemessen).",
    "How far the camera sees, as a factor: 1 is the game itself, above 1 shows more around you (like a wide-angle lens), below 1 less (like a mild zoom). 0.70 to 1.50, typed with a point. Applies at once to every camera of the output's shape, first person and cutscenes too. Very wide: edges stretch, far things may load in later (not measured)."];
#[rustfmt::skip]
const HELP_LENS: [&str; 2] = [
    "AUS: die Lichtreflexe von Sonne und Lampen im Bild, wie bei einer Kamera ohne Streulichtblende, werden auf das Mindeste gedreht, mit der Einstellung des Fotomodus des Spiels, jedes Bild. AN: wie das Spiel es hat. Wirkt sofort. FEHLT: das Spiel hat diese Einstellung (noch) nicht geladen, dann wirkt AUS nicht.",
    "OFF: the flares of the sun and lamps in the picture, like a camera without a lens hood, are turned down to the least, with the game's own photo mode setting, every frame. ON: as the game has it. Applies at once. MISSING: the game has not loaded that setting (yet), and OFF does nothing then."];
#[rustfmt::skip]
const HELP_HIDDEN: [&str; 2] = [
    "AN: das Spielmenü zeigt Zeilen, die die Konsolenfassung versteckt, wie eine zugeklebte Schublade, die immer da war. Kamera > Ego-Perspektive: Sichtfeld zu Fuß und im Fahrzeug, Ausrichten, Kopfwippen, Ego-Sicht bei Sturz, in Deckung, im Fahrzeug, Haubenkamera, unter Wasser. Steuerung > Ego-Zielen und Umsehen: Empfindlichkeit, Beschleunigung. Maus bleibt versteckt. Das Spiel speichert die Werte selbst. Kamerazeilen ohne Namen: siehe MENÜ-NAMEN ANZEIGEN. Ab nächstem Öffnen des Spielmenüs, sonst Neustart. Ungetestet.",
    "ON: the game's menu shows rows its console build hides, like a drawer that was always there, only taped shut. Camera > First Person: field of view on foot and in vehicles, auto level, head bob, first person in ragdoll, cover, vehicles, hood camera, underwater. Controller > First Person Aim and Look: sensitivity, acceleration. Mouse rows stay hidden. The game saves the values itself. Camera rows have no names: see SHOW MENU NAMES. From the next opening of the game's menu, else a restart. Not tested."];
#[rustfmt::skip]
const HELP_NAMES: [&str; 2] = [
    "Zeigt rechts am Bildrand eine nummerierte Liste der Zeilen, die VERSTECKTE EINSTELLUNGEN im Spielmenü einblendet, nach Seite (Kamera, Steuerung), wie ein Spickzettel neben dem Menü. Die Kamerazeilen haben im Spiel keinen Namen, die Steuerungszeilen heißen wie die normalen (jeder Name zweimal). Das Spielmenü bleibt bedienbar; F1 holt dieses Menü zurück. Reihenfolge wie im Spielmenü (im Spiel geprüft). Nur mit VERSTECKTE EINSTELLUNGEN an.",
    "Shows a numbered list at the right edge of the rows UNLOCK HIDDEN SETTINGS adds to the game's menu, by page (camera, controller), like a cheat sheet beside the menu. The camera rows have no name in the game, the controller rows are named like the usual ones (each name twice). The game's menu stays usable; F1 brings this menu back. Order as in the game's menu (checked in the game). Only with UNLOCK HIDDEN SETTINGS on."];
pub(super) const ABOUT_NAMES: [&str; 3] = [
    "ENTER: THIS BOX CLOSES AND THE HIDDEN ROWS' NAMES STAND",
    "AT THE RIGHT EDGE, NUMBERED, BESIDE THE GAME'S MENU. F1",
    "BRINGS THIS BOX BACK. ONLY WITH THE LINE ABOVE ON.",
];
#[rustfmt::skip]
const HELP_WEATHER: [&str; 2] = [
    "AN: die Jahreszeit des Wetters folgt dem Story-Fortschritt. Sonst bleibt es oft im Winter-Wetter hängen: kaum Regen, kein Sturm, wie ein Kalender, den keiner umblättert. Kommt ein neues Kapitel, wechselt sie. Missionen, die das Wetter selbst setzen, haben Vorrang. Nach VI-Patch (PS5) von ZiZc3, github.com/ZiZc3/VI-Patch, Funde von idarius und TaPiOn-. Wirkt sofort. AUS: wie das Spiel. Nicht im Spiel getestet.",
    "ON: the weather's season follows the story's progress. Else it often stays stuck in winter weather: hardly any rain, no storms, like a calendar no one turns over. A new chapter turns it. Missions that set the weather themselves come first. After VI-Patch (PS5) by ZiZc3, github.com/ZiZc3/VI-Patch, findings by idarius and TaPiOn-. Applies at once. OFF: as the game has it. Not tested in the game."];
pub(super) const ABOUT_WEATHER: [&str; 3] = [
    "ON: THE WEATHER'S SEASON FOLLOWS THE STORY (RAIN, STORMS,",
    "FOG COME BACK), AFTER VI-PATCH (PS5). OFF: THE GAME'S.",
    "APPLIES AT ONCE AND IS SAVED. NOT TRIED IN THE GAME.",
];
#[rustfmt::skip]
const HELP_MANUAL: [&str; 2] = [
    "Links/Rechts wählt ein Wetter des Spiels, Enter bestellt es, wie eine Mission es tut, ohne Cheat: Speichern und Erfolge bleiben, wie sie sind. Es bleibt, bis SPIEL ENTSCHEIDET gewählt wird (Enter): dann lässt das Spiel es los, sofort oder über 45 Sekunden, und wechselt normal weiter. Hält eine Mission das Wetter, passiert nichts (MISSION); setzt eine später eigenes Wetter, gewinnt sie (BEENDET). Nicht im Spielstand, nicht in der Einstellungsdatei: nach Neustart entscheidet das Spiel. Nicht im Spiel getestet.",
    "Left/Right picks one of the game's weathers, Enter orders it, the way a mission does, no cheat: saving and achievements stay as they are. It stays until GAME DECIDES is picked (Enter): then the game lets it go, at once or over 45 seconds, and goes on as usual. While a mission holds the weather nothing happens (MISSION); if one sets its own later, it wins (ENDED). Not in the save, not in the settings file: after a restart the game decides. Not tested in the game."];
#[rustfmt::skip]
const HELP_CHANGE: [&str; 2] = [
    "Wie das bestellte Wetter kommt: SOFORT, wie ein Schnitt im Film, oder über 10, 30, 60 Sekunden, wie aufziehende Wolken. Gilt für das nächste bestellte Wetter. Gespeichert.",
    "How the weather ordered comes: AT ONCE, like a cut in a film, or over 10, 30, 60 seconds, like clouds drawing in. For the next weather ordered. Saved."];
pub(super) const ABOUT_MANUAL: [&str; 3] = [
    "LEFT/RIGHT PICKS A WEATHER OF THE GAME, ENTER ORDERS IT,",
    "HELD UNTIL GAME DECIDES. A MISSION'S OWN WEATHER WINS.",
    "NOT SAVED. NOT TRIED IN THE GAME.",
];
pub(super) const ABOUT_CHANGE: [&str; 3] = [
    "HOW THE WEATHER ORDERED COMES: AT ONCE, OR OVER 10, 30",
    "OR 60 SECONDS. FOR THE NEXT ONE ORDERED. SAVED.",
    "",
];
pub(super) const ABOUT_HIDDEN: [&str; 3] = [
    "ON: THE GAME'S MENU SHOWS ITS HIDDEN FIRST PERSON ROWS",
    "(CAMERA, CONTROLLER). THE GAME SAVES THEIR VALUES ITSELF.",
    "NEXT TIME ITS MENU OPENS, ELSE AFTER A RESTART.",
];
pub(super) const ABOUT_FOV: [&str; 3] = [
    "THE CAMERA'S FIELD OF VIEW AS A FACTOR: 1 IS THE GAME'S.",
    "LEFT/RIGHT MOVES THE SLIDER, ENTER TYPES ONE (0.70 TO",
    "1.50, A POINT). APPLIES AT ONCE AND IS SAVED.",
];
pub(super) const ABOUT_LENS: [&str; 3] = [
    "OFF: THE GAME'S OWN PHOTO MODE SETTING FOR THE LEAST LENS",
    "FLARES, EVERY FRAME. ON: AS THE GAME HAS IT.",
    "APPLIES AT ONCE AND IS SAVED.",
];
/// What a line of ours whose hook is not in says, and the note that goes with it.
pub(super) const ABOUT_NOT_ACTIVE: [&str; 3] = [
    "NOT ACTIVE: THE PLACE IN THE GAME'S CODE WAS NOT THE ONE",
    "EXPECTED (ANOTHER BUILD?), SO NOTHING WAS CHANGED THERE.",
    "THE LOG SAYS WHY. THE VALUE IS STILL SAVED.",
];

/// The note after the hidden rows' switch, `saved` being what the save said: saved and the rows
/// found, where it applies; saved and not found, that nothing changes; else the save's own.
fn hidden_note(state: State, saved: &'static str) -> &'static str {
    match (saved == OWN_SAVED, state) {
        (true, State::Active) => HIDDEN_SAVED,
        (true, _) => HIDDEN_SAVED_NOT_ACTIVE,
        (false, _) => saved,
    }
}

/// The note after the weather fix's switch: saved and the hook in, at once; saved and not in,
/// that nothing changes; else the save's own.
fn weather_note(state: State, saved: &'static str) -> &'static str {
    match (saved == OWN_SAVED, state) {
        (true, State::Active) => OWN_SAVED,
        (true, _) => HIDDEN_SAVED_NOT_ACTIVE,
        (false, _) => saved,
    }
}

/// MANUAL WEATHER's mark: not in (NOT ACTIVE), else what became of the last weather asked.
fn manual_mark() -> &'static str {
    use vfx::Manual;
    if vfx::manual_state() != State::Active {
        return state_mark(vfx::manual_state());
    }
    match vfx::manual_outcome() {
        Manual::Game => " LIVE",
        Manual::Waiting => " WAITING",
        Manual::Changing => " CHANGING",
        Manual::Held => " HELD",
        Manual::Mission => " MISSION",
        Manual::NotThere => " MISSING",
        Manual::Ended => " ENDED",
    }
}

/// The mark after one of our lines: what its hook does.
fn state_mark(s: State) -> &'static str {
    match s {
        State::Active => " LIVE",
        State::Missing => " MISSING",
        State::Refused | State::NotInstalled => " NOT ACTIVE",
    }
}

/// The lines after the options.
const SAVE: usize = 0;
const PERSISTENT: usize = 1;
const RESET_ADVANCED: usize = 2;
const BACK: usize = 3;
const ACTIONS: [&str; 4] = ["SAVE TO SETTINGS.XML (NEXT START)", "PERSISTENT (EVERY START)", "RESET ADVANCED", "BACK TO THE SETTINGS"];
/// The line before the ADVANCED settings: shown so in both languages.
pub(super) const ADVANCED: &str = "ADVANCED";
/// The mark of an ADVANCED setting the file does not hold.
const NOT_IN_FILE: &str = "NOT IN SETTINGS.XML - THE GAME'S DEFAULT";
pub(super) const TITLE: &str = "GAME SETTINGS (THE GAME'S OWN)            ESC GOES BACK";
pub(super) const KEYS: &str = "UP/DOWN PICK  LEFT/RIGHT SLIDER  ENTER TYPES OR DOES IT";
/// The note while nothing else is said.
pub(super) const NOTE: &str = "* = CHANGED, NOT SAVED. SAVE: APPLIES AT THE NEXT START";
const LEAVE: &str = "NOT SAVED: BACK AGAIN DROPS THE CHANGES";
/// The slider's cells.
const BAR: usize = 10;
/// The label's column.
const LABEL: usize = 24;

#[rustfmt::skip]
const HELP_SAVE: [&str; 2] = [
    "Schreibt die geänderten Werte in settings.xml des Spiels; beim ersten Mal bleibt die alte Datei als settings.xml.victory-backup, wie einen Kassenzettel aufheben. Das Spiel liest sie beim nächsten Start. Nicht geänderte Werte bleiben Byte für Byte, wie sie waren.",
    "Writes the changed values into the game's settings.xml; the first time, the old file is kept as settings.xml.victory-backup, like keeping the receipt. The game reads it at its next start. Values not changed stay byte for byte as they were."];
#[rustfmt::skip]
const HELP_PERSISTENT: [&str; 2] = [
    "AN: die Werte, die SPEICHERN schrieb, werden bei jedem Start erneut in die Datei geschrieben, so kann das Spielmenü sie nicht dauerhaft ändern, wie ein Thermostat, das jeden Morgen die Temperatur zurückstellt. AUS: SPEICHERN schreibt einmal, das Spiel darf sie später ändern.",
    "ON: the values SAVE wrote are written into the file again at every start, so the game's own menu cannot undo them for good, like a thermostat that sets the temperature back every morning. OFF: SAVE writes once, and the game may change them later."];
#[rustfmt::skip]
const HELP_ADVANCED: [&str; 2] = [
    "Qualitätseinstellungen, die das Spiel hat, die aber nicht in seiner settings.xml stehen. SPEICHERN fügt nur geänderte ein, in die richtige Gruppe; ADVANCED ZURÜCKSETZEN nimmt sie wieder heraus, wie Klebezettel, die man wieder abzieht. Ob das Spiel sie von dort übernimmt, ist nicht getestet.",
    "Quality settings the game has but its settings.xml does not hold. SAVE adds only those changed, into the right group; RESET ADVANCED takes them out again, like sticky notes you peel off. Whether the game takes them from there is not tested."];
#[rustfmt::skip]
const HELP_RESET_ADVANCED: [&str; 2] = [
    "Nimmt jede ADVANCED-Einstellung aus settings.xml und aus den dauerhaften Werten. Der Rest der Datei bleibt Byte für Byte. Hilft, wenn das Spiel danach Probleme macht; sonst bleibt die Sicherung settings.xml.victory-backup.",
    "Takes every ADVANCED setting out of settings.xml and out of the kept values. The rest of the file stays byte for byte. Helps if the game has trouble after them; else there is the backup settings.xml.victory-backup."];
/// What each ADVANCED setting's note says after its own sentence.
#[rustfmt::skip]
const HELP_ADVANCED_ROW: [&str; 2] = [
    "Nicht in settings.xml; ob das Spiel es von dort liest, ist nicht getestet. Bei Problemen ADVANCED ZURÜCKSETZEN oder die Sicherung settings.xml.victory-backup. BENUTZERDEFINIERT und SPEZIAL sind nicht dokumentiert: zuerst ULTRA, die beiden auf eigenes Risiko.",
    "Not in settings.xml; whether the game reads it from there is not tested. If there is trouble, RESET ADVANCED or the backup settings.xml.victory-backup. CUSTOM and SPECIAL are not documented: try ULTRA first, those two at your own risk."];
#[rustfmt::skip]
const HELP_BACK: [&str; 2] = [
    "Zurück zu den VIctory-Einstellungen. Nicht gespeicherte Änderungen gehen verloren (ein zweites Zurück bestätigt das). Hier fehlt, was der Launcher selbst setzt, etwa Ausgabe- und Oberflächengröße und der FSR-Modus.",
    "Back to the VIctory settings. Changes not saved are dropped (a second Back confirms it). Not offered here: what the launcher sets itself, such as the output and interface size and the FSR mode."];

pub(super) const ABOUT_SAVE: [&str; 3] = [
    "WRITES THE CHANGED VALUES INTO THE GAME'S SETTINGS.XML,",
    "KEEPING IT AS SETTINGS.XML.VICTORY-BACKUP THE FIRST TIME.",
    "THE GAME READS IT AT ITS NEXT START.",
];
pub(super) const ABOUT_PERSISTENT: [&str; 3] = [
    "ON: WHAT SAVE WROTE IS WRITTEN AGAIN AT EVERY START, SO",
    "THE GAME'S OWN MENU CANNOT UNDO IT FOR GOOD. OFF: SAVE",
    "WRITES IT ONCE AND THE GAME MAY CHANGE IT LATER.",
];
pub(super) const ABOUT_ADVANCED: [&str; 3] = [
    "QUALITY SETTINGS THE GAME HAS, BUT NOT ITS SETTINGS.XML.",
    "SAVE ADDS ONLY THOSE CHANGED; RESET ADVANCED TAKES THEM",
    "OUT. NOT TESTED WHETHER THE GAME READS THEM THERE.",
];
pub(super) const ABOUT_ADVANCED_DEFAULT: [&str; 3] = [
    "NOT IN SETTINGS.XML: THE GAME'S DEFAULT IS SHOWN.",
    "LEFT/RIGHT OR ENTER CHANGES THE LEVEL; SAVE ADDS IT TO",
    "THE FILE. NOT TESTED WHETHER THE GAME READS IT THERE.",
];
pub(super) const ABOUT_ADVANCED_IN_FILE: [&str; 3] = [
    "IN SETTINGS.XML, ADDED BY SAVE. LEFT/RIGHT OR ENTER",
    "CHANGES THE LEVEL. RESET ADVANCED TAKES IT OUT. NOT",
    "TESTED WHETHER THE GAME READS IT THERE.",
];
pub(super) const ABOUT_RESET_ADVANCED: [&str; 3] = [
    "TAKES EVERY ADVANCED SETTING OUT OF SETTINGS.XML AND OUT",
    "OF THE KEPT VALUES. THE REST OF THE FILE STAYS AS IT IS.",
    "",
];
pub(super) const ABOUT_BACK: [&str; 3] = [
    "BACK TO THE VICTORY SETTINGS. CHANGES NOT SAVED ARE",
    "DROPPED. LEFT OUT HERE: WHAT THE LAUNCHER SETS ITSELF",
    "(OUTPUT AND UI SIZE, FSR MODE).",
];

/// What a key did: the note to show (none: the usual one), and whether the page is left.
pub(super) struct Done {
    pub(super) note: Option<String>,
    pub(super) back: bool,
    /// SHOW MENU NAMES was asked, and the rows are shown: the box gives way to their list.
    pub(super) names: bool,
}

impl Done {
    fn say(note: impl Into<String>) -> Done {
        Done { note: Some(note.into()), back: false, names: false }
    }
    fn quiet() -> Done {
        Done { note: None, back: false, names: false }
    }
}

pub(super) struct Page {
    path: PathBuf,
    doc: Doc,
    /// The options the file has, in [`gs::SPECS`]'s order, their values as read and as now.
    specs: Vec<&'static Spec>,
    read: Vec<String>,
    values: Vec<String>,
    pub(super) at: usize,
    /// The value being typed, while the input is open.
    input: Option<String>,
    kept: Option<PathBuf>,
    persistent: bool,
    /// The ADVANCED settings' levels as the file holds them (None: not in it), and as now (None:
    /// not in it and not changed: the title's default is shown).
    adv_read: Vec<Option<u8>>,
    adv_now: Vec<Option<u8>>,
    /// BACK was asked with changes not saved: the next one leaves.
    warned: bool,
    /// Our VIEW lines' values ([`vfx`]), as they work now.
    fov: f64,
    lens_off: bool,
    vignette_off: bool,
    /// The depth of field asked off (for the next start, if not as this run has it).
    dof_off: bool,
    hidden_on: bool,
    weather_on: bool,
    /// MANUAL WEATHER's pick (0: GAME DECIDES, else `view_fx::WEATHERS[pick - 1]`), and WEATHER
    /// CHANGE's (index in `view_fx::WEATHER_CHANGES`).
    pick: usize,
    change: usize,
    /// Why the game's file is not there (the page shows only the VIEW lines' work then).
    no_file: Option<&'static str>,
}

/// The key's character in an input: digits (both rows), minus, point, comma (refused later).
/// The number pad's decimal key is a point here, whatever the keyboard prints on it.
fn character(vk: u16) -> Option<char> {
    match vk {
        0x30..=0x39 => char::from_digit(u32::from(vk - 0x30), 10),
        0x60..=0x69 => char::from_digit(u32::from(vk - 0x60), 10),
        VK_OEM_MINUS | VK_SUBTRACT => Some('-'),
        VK_OEM_PERIOD | VK_DECIMAL => Some('.'),
        VK_OEM_COMMA => Some(','),
        _ => None,
    }
}

/// The keys an input reads, beside the menu's own (`watch_keys`).
pub(super) fn typing_keys() -> impl Iterator<Item = u16> {
    (0x30..=0x39).chain(0x60..=0x69).chain([VK_OEM_MINUS, VK_SUBTRACT, VK_OEM_PERIOD, VK_DECIMAL, VK_OEM_COMMA, VK_BACK])
}

/// A value as its line shows it: a switch's `true` as ON, else as the file has it.
fn shown(kind: Kind, value: &str) -> &str {
    match (kind, value) {
        (Kind::Bool, "true") => "ON",
        (Kind::Bool, _) => "OFF",
        (_, "") => "-",
        _ => value,
    }
}

/// A number as the about lines say it (`1`, `0.0625`, `-2`).
fn number(v: f64) -> String {
    format!("{v}")
}

impl Page {
    /// The running game's file (`save_share::data`), or why there is none.
    pub(super) fn open() -> Result<Page, &'static str> {
        let Some(data) = crate::save_share::data() else { return Ok(Page::without_file("DATA FOLDER NOT KNOWN IN THIS START")) };
        let path = gs::xml_path(&data);
        let Ok(text) = std::fs::read_to_string(&path) else {
            return Ok(Page::without_file("NO SETTINGS.XML YET: THE GAME WRITES IT WHEN IT SAVES"));
        };
        Page::of(path, text, gs::kept_file()).map_err(|e| {
            tracing::warn!(error = %e, "game settings: settings.xml not read");
            "SETTINGS.XML COULD NOT BE READ"
        })
    }

    /// The page without the game's file (`why`): the VIEW lines, ADVANCED shown at the title's
    /// defaults, SAVE and RESET ADVANCED saying `why`.
    fn without_file(why: &'static str) -> Page {
        let doc = Doc::parse(format!("<{0}></{0}>", gs::ROOT)).unwrap_or_else(|_| unreachable!("an empty root parses"));
        let mut page = Page::with_doc(PathBuf::new(), doc, None);
        page.no_file = Some(why);
        page
    }

    pub(super) fn of(path: PathBuf, text: String, kept: Option<PathBuf>) -> std::io::Result<Page> {
        Ok(Page::with_doc(path, Doc::parse(text)?, kept))
    }

    fn with_doc(path: PathBuf, doc: Doc, kept: Option<PathBuf>) -> Page {
        let specs: Vec<&'static Spec> = gs::SPECS.iter().filter(|s| doc.get(s.key).is_some()).collect();
        let read: Vec<String> = specs.iter().map(|s| doc.get(s.key).unwrap_or_default().to_owned()).collect();
        let persistent = kept.as_deref().is_some_and(|k| Kept::read(k).on);
        let adv_read = Self::levels_in(&doc);
        Page {
            path,
            doc,
            specs,
            values: read.clone(),
            read,
            at: 0,
            input: None,
            kept,
            persistent,
            warned: false,
            adv_now: adv_read.clone(),
            adv_read,
            fov: f64::from(vfx::fov_factor()),
            lens_off: vfx::lens_flare_off(),
            vignette_off: vfx::vignette_off(),
            dof_off: vfx::dof_off(),
            hidden_on: vfx::hidden_on(),
            weather_on: vfx::weather_fix_on(),
            pick: vfx::weather_now().map_or(0, |i| i + 1),
            change: vfx::WEATHER_CHANGES.iter().position(|s| *s == vfx::weather_change()).unwrap_or(0),
            no_file: None,
        }
    }

    /// The file's option of row `row`, by its place in [`Page::specs`].
    fn spec_of(&self, row: usize) -> Option<usize> {
        row.checked_sub(OWN).filter(|i| *i < self.specs.len())
    }

    fn spec(&self) -> Option<usize> {
        self.spec_of(self.at)
    }

    /// The FOV factor `f` (in range: the input and the slider see to it) from now on, and saved.
    fn set_fov(&mut self, f: f64) -> Done {
        self.fov = (f * 1e6).round() / 1e6;
        vfx::set_fov(self.fov);
        Done::say(self.saved(vfx::FOV_VAR, &vfx::fov_text(self.fov)))
    }

    /// The lens flares off or on from now on, and saved (`0`: off; unset: the game's).
    fn toggle_lens(&mut self) -> Done {
        self.lens_off = !self.lens_off;
        vfx::set_lens_flare_off(self.lens_off);
        Done::say(self.saved(vfx::LENS_FLARE_VAR, if self.lens_off { "0" } else { "" }))
    }

    /// The vignette off or on from now on, and saved (`0`: off; unset: the game's).
    fn toggle_vignette(&mut self) -> Done {
        self.vignette_off = !self.vignette_off;
        vfx::set_vignette_off(self.vignette_off);
        Done::say(self.saved(vfx::VIGNETTE_VAR, if self.vignette_off { "0" } else { "" }))
    }

    /// The depth of field asked off or on, saved for the next start (`0`: off; unset: the game's).
    fn toggle_dof(&mut self) -> Done {
        self.dof_off = !self.dof_off;
        vfx::set_dof_off(self.dof_off);
        let saved = self.saved(vfx::DOF_VAR, if self.dof_off { "0" } else { "" }) == OWN_SAVED;
        Done::say(if saved { DOF_SAVED } else { DOF_NOT_SAVED })
    }

    /// The game's hidden settings rows shown or not from now on, and saved (`1`: shown, `0`: the
    /// game's).
    fn toggle_hidden(&mut self) -> Done {
        self.hidden_on = !self.hidden_on;
        vfx::set_hidden(self.hidden_on);
        let saved = self.saved(vfx::HIDDEN_VAR, if self.hidden_on { "1" } else { "0" });
        Done::say(hidden_note(vfx::hidden_state(), saved))
    }

    /// The weather fix on or off from now on, and saved (`1`: on, `0`: the game's).
    fn toggle_weather(&mut self) -> Done {
        self.weather_on = !self.weather_on;
        vfx::set_weather_fix(self.weather_on);
        let saved = self.saved(vfx::WEATHER_VAR, if self.weather_on { "1" } else { "0" });
        Done::say(weather_note(vfx::weather_state(), saved))
    }

    /// MANUAL WEATHER: the pick asked of the game (GAME DECIDES lets ours go).
    fn ask_weather(&self) -> Done {
        if vfx::manual_state() != State::Active {
            return Done::say(MANUAL_NOT_ACTIVE);
        }
        vfx::ask_weather(self.pick.checked_sub(1));
        Done::say(MANUAL_ASKED)
    }

    /// The pick now in the game (0: GAME DECIDES).
    fn applied(&self) -> usize {
        vfx::weather_now().map_or(0, |i| i + 1)
    }

    /// WEATHER CHANGE a step on, and saved.
    fn step_change(&mut self, step: isize) -> Done {
        let n = vfx::WEATHER_CHANGES.len() as isize;
        self.change = (self.change as isize + step).rem_euclid(n) as usize;
        let s = vfx::WEATHER_CHANGES[self.change];
        vfx::set_weather_change(s);
        Done::say(if self.saved(vfx::WEATHER_CHANGE_VAR, &s.to_string()) == OWN_SAVED { CHANGE_SAVED } else { OWN_NOT_SAVED })
    }

    /// SHOW MENU NAMES: the list, if the game's menu has the rows; else why not (on, but not
    /// found: NOT ACTIVE; off: turn it on first).
    fn names(&self) -> Done {
        match (self.hidden_on, vfx::hidden_state()) {
            (true, State::Active) => Done { note: None, back: false, names: true },
            (true, _) => Done::say(super::names::NOT_ACTIVE),
            (false, _) => Done::say(super::names::OFF),
        }
    }

    /// `var` set to `value` in this run's environment and in the settings file; the note.
    fn saved(&self, var: &str, value: &str) -> &'static str {
        // (Not in tests: they run side by side and share the environment.)
        #[cfg(not(test))]
        // SAFETY: this run's own variables, read by `view_fx` once at its first use (done by
        // now: the page read them); std holds its lock over the environment.
        unsafe {
            if value.is_empty() {
                std::env::remove_var(var);
            } else {
                std::env::set_var(var, value);
            }
        }
        if super::save_var(var, value) { OWN_SAVED } else { OWN_NOT_SAVED }
    }

    /// The ADVANCED settings' levels `doc` holds.
    fn levels_in(doc: &Doc) -> Vec<Option<u8>> {
        gs::ADVANCED.iter().map(|a| doc.get(a.key).and_then(|v| v.parse().ok())).collect()
    }

    fn rows(&self) -> usize {
        OWN + self.specs.len() + 1 + gs::ADVANCED.len() + ACTIONS.len()
    }

    /// The row of the ADVANCED line.
    fn header(&self) -> usize {
        OWN + self.specs.len()
    }

    /// The ADVANCED setting of row `row`, by its place.
    fn adv_of(&self, row: usize) -> Option<usize> {
        row.checked_sub(self.header() + 1).filter(|i| *i < gs::ADVANCED.len())
    }

    fn adv(&self) -> Option<usize> {
        self.adv_of(self.at)
    }

    fn action(&self) -> Option<usize> {
        self.at.checked_sub(self.header() + 1 + gs::ADVANCED.len())
    }

    /// The level shown for ADVANCED setting `i`: the one set, else the title's default.
    fn level(&self, i: usize) -> u8 {
        self.adv_now[i].unwrap_or(gs::ADVANCED[i].default)
    }

    /// The changed values, by path (ADVANCED ones as their level's number).
    fn changes(&self) -> Vec<(String, String)> {
        let options = self
            .specs
            .iter()
            .zip(self.values.iter().zip(&self.read))
            .filter(|(_, (now, was))| now != was)
            .map(|(s, (now, _))| (s.key.to_owned(), now.clone()));
        let advanced = gs::ADVANCED
            .iter()
            .zip(self.adv_now.iter().zip(&self.adv_read))
            .filter_map(|(a, (now, was))| now.filter(|_| now != was).map(|l| (a.key.to_owned(), l.to_string())));
        options.chain(advanced).collect()
    }

    /// ADVANCED setting `i` a level `step` (+1 / -1) on, round the ends of those offered.
    fn step_level(&mut self, i: usize, step: isize) {
        let levels = gs::ADVANCED[i].levels();
        let now = levels.iter().position(|l| *l == self.level(i)).unwrap_or(0) as isize;
        self.adv_now[i] = Some(levels[(now + step).rem_euclid(levels.len() as isize) as usize]);
    }

    /// A key pressed while the page is shown.
    pub(super) fn key(&mut self, vk: u16) -> Done {
        if let Some(typed) = self.input.as_mut() {
            let spec = self.at.checked_sub(OWN).filter(|i| *i < self.specs.len());
            let kind = spec.map_or(vfx::FOV_KIND, |i| self.specs[i].kind);
            return match vk {
                VK_ESCAPE => {
                    self.input = None;
                    Done::say("INPUT CANCELLED")
                }
                VK_BACK => {
                    typed.pop();
                    Done::quiet()
                }
                VK_RETURN => match gs::parse_input(kind, typed) {
                    Ok(value) => {
                        self.input = None;
                        let Some(i) = spec else {
                            return self.set_fov(value.parse().unwrap_or(vfx::FOV_DEFAULT));
                        };
                        self.values[i] = value;
                        self.warned = false;
                        Done::quiet()
                    }
                    Err(r) => Done::say(r.say(kind)),
                },
                _ => match character(vk) {
                    Some(c) => match gs::typed(kind, typed, c) {
                        Ok(()) => {
                            typed.push(c);
                            Done::quiet()
                        }
                        Err(r) => Done::say(r.say(kind)),
                    },
                    None => Done::quiet(),
                },
            };
        }
        let n = self.rows();
        let leaving = matches!(vk, VK_ESCAPE) || (vk == VK_RETURN && self.action() == Some(BACK));
        if !leaving {
            self.warned = matches!(vk, VK_UP | VK_DOWN) && self.warned;
        }
        match vk {
            VK_UP => self.at = (self.at + n - 1) % n,
            VK_DOWN => self.at = (self.at + 1) % n,
            _ if leaving => {
                if self.changes().is_empty() || std::mem::replace(&mut self.warned, true) {
                    return Done { note: None, back: true, names: false };
                }
                return Done::say(LEAVE);
            }
            VK_LEFT | VK_RIGHT if self.at == FOV => {
                let next: f64 = gs::stepped(vfx::FOV_KIND, &vfx::fov_text(self.fov), if vk == VK_LEFT { -1 } else { 1 }).parse().unwrap_or(vfx::FOV_DEFAULT);
                return self.set_fov(next);
            }
            VK_RETURN if self.at == FOV => {
                self.input = Some(String::new());
                return Done::say("TYPE A VALUE, ENTER SETS IT, ESC CANCELS");
            }
            VK_LEFT | VK_RIGHT | VK_RETURN if self.at == LENS => return self.toggle_lens(),
            VK_LEFT | VK_RIGHT | VK_RETURN if self.at == VIGNETTE => return self.toggle_vignette(),
            VK_LEFT | VK_RIGHT | VK_RETURN if self.at == DOF => return self.toggle_dof(),
            VK_LEFT | VK_RIGHT | VK_RETURN if self.at == HIDDEN => return self.toggle_hidden(),
            VK_RETURN if self.at == NAMES => return self.names(),
            VK_LEFT | VK_RIGHT | VK_RETURN if self.at == WEATHER => return self.toggle_weather(),
            VK_LEFT | VK_RIGHT if self.at == MANUAL => {
                let n = WEATHER_NAMES.len();
                self.pick = (self.pick + if vk == VK_LEFT { n - 1 } else { 1 }) % n;
                return Done::say(MANUAL_PICKED);
            }
            VK_RETURN if self.at == MANUAL => return self.ask_weather(),
            VK_LEFT | VK_RIGHT | VK_RETURN if self.at == CHANGE => return self.step_change(if vk == VK_LEFT { -1 } else { 1 }),
            VK_RETURN | VK_LEFT | VK_RIGHT if self.no_file.is_some() && matches!(self.action(), Some(SAVE | PERSISTENT | RESET_ADVANCED)) => {
                return Done::say(self.no_file.unwrap_or_default());
            }
            VK_LEFT | VK_RIGHT | VK_RETURN if self.action() == Some(PERSISTENT) => return self.toggle_persistent(),
            VK_RETURN if self.action() == Some(SAVE) => return self.save(),
            VK_RETURN if self.action() == Some(RESET_ADVANCED) => return self.reset_advanced(),
            VK_LEFT | VK_RIGHT | VK_RETURN if self.adv().is_some() => {
                let i = self.adv().unwrap_or_default();
                self.step_level(i, if vk == VK_LEFT { -1 } else { 1 });
                self.warned = false;
            }
            VK_LEFT | VK_RIGHT if self.spec().is_some() => {
                let i = self.spec().unwrap_or_default();
                let kind = self.specs[i].kind;
                self.values[i] = gs::stepped(kind, &self.values[i], if vk == VK_LEFT { -1 } else { 1 });
            }
            VK_RETURN if self.spec().is_some() => {
                let i = self.spec().unwrap_or_default();
                let kind = self.specs[i].kind;
                if kind == Kind::Bool {
                    self.values[i] = gs::stepped(kind, &self.values[i], 1);
                } else {
                    self.input = Some(String::new());
                    return Done::say("TYPE A VALUE, ENTER SETS IT, ESC CANCELS");
                }
            }
            _ => {}
        }
        Done::quiet()
    }

    /// SAVE: the changes into the file (atomically, a backup first the first time) and into the
    /// kept values.
    fn save(&mut self) -> Done {
        let changes = self.changes();
        if changes.is_empty() {
            return Done::say("NOTHING CHANGED");
        }
        for (k, v) in &changes {
            if gs::advanced(k).is_some() && self.doc.get(k).is_none() {
                self.doc.insert(k, v);
            } else {
                self.doc.set(k, v);
            }
        }
        if let Err(e) = gs::write_xml(&self.path, self.doc.text()) {
            tracing::warn!(error = %e, path = %self.path.display(), "game settings: not saved");
            return Done::say("COULD NOT WRITE SETTINGS.XML");
        }
        tracing::info!(changed = changes.len(), path = %self.path.display(), "game settings: saved");
        self.read = self.values.clone();
        self.adv_read = Self::levels_in(&self.doc);
        self.adv_now = self.adv_read.clone();
        self.warned = false;
        let kept = self.kept.as_deref().map(|path| {
            let mut kept = Kept::read(path);
            kept.merge(&changes);
            kept.write(path)
        });
        if let Some(Err(e)) = kept {
            tracing::warn!(error = %e, "game settings: kept values not written");
            return Done::say("SAVED, BUT THE KEPT VALUES COULD NOT BE WRITTEN");
        }
        Done::say(format!("{} SAVED. APPLIES AT THE NEXT START OF THE GAME", changes.len()))
    }

    /// RESET ADVANCED: every ADVANCED setting out of the file (a backup first the first time) and
    /// out of the kept values; the rest of the file as it was.
    fn reset_advanced(&mut self) -> Done {
        let held: Vec<&str> = gs::ADVANCED.iter().map(|a| a.key).filter(|k| self.doc.get(k).is_some()).collect();
        let mut removed = 0;
        for key in &held {
            removed += usize::from(self.doc.remove(key));
        }
        if removed > 0
            && let Err(e) = gs::write_xml(&self.path, self.doc.text())
        {
            tracing::warn!(error = %e, path = %self.path.display(), "game settings: advanced not removed");
            return Done::say("COULD NOT WRITE SETTINGS.XML");
        }
        if let Some(path) = self.kept.as_deref() {
            let mut kept = Kept::read(path);
            let before = kept.values.len();
            kept.values.retain(|(k, _)| gs::advanced(k).is_none());
            if kept.values.len() != before && kept.write(path).is_err() {
                return Done::say("COULD NOT WRITE VICTORY-GAME-SETTINGS.TXT");
            }
        }
        self.adv_read = Self::levels_in(&self.doc);
        self.adv_now = self.adv_read.clone();
        if removed == 0 {
            return Done::say("NO ADVANCED SETTING IN SETTINGS.XML");
        }
        tracing::info!(removed, path = %self.path.display(), "game settings: advanced removed");
        Done::say(format!("{removed} ADVANCED SETTINGS TAKEN OUT OF SETTINGS.XML"))
    }

    fn toggle_persistent(&mut self) -> Done {
        let Some(path) = self.kept.as_deref() else { return Done::say("NO FOLDER FOR THE SETTINGS FILE") };
        let mut kept = Kept::read(path);
        kept.on = !self.persistent;
        match kept.write(path) {
            Ok(()) => {
                self.persistent = kept.on;
                Done::say(if kept.on { "PERSISTENT ON: SAVED VALUES COME BACK AT EVERY START" } else { "PERSISTENT OFF: SAVE WRITES ONCE" })
            }
            Err(e) => {
                tracing::warn!(error = %e, "game settings: persistent not written");
                Done::say("COULD NOT WRITE VICTORY-GAME-SETTINGS.TXT")
            }
        }
    }

    /// Each row's line, in `lang`.
    pub(super) fn row(&self, lang: Lang, row: usize) -> String {
        let cursor = if row == self.at { '>' } else { ' ' };
        if row == FOV {
            let mark = state_mark(vfx::fov_state());
            if row == self.at
                && let Some(typed) = &self.input
            {
                return format!("{cursor} {:<LABEL$} {}: {typed}_", tr(lang, FOV_LABEL), tr(lang, "INPUT"));
            }
            let filled = gs::fraction(vfx::FOV_KIND, &vfx::fov_text(self.fov)).map_or(0, |f| (f * BAR as f64).round() as usize);
            return format!("{cursor} {:<LABEL$} [{}{}] {:.2}{}", tr(lang, FOV_LABEL), "=".repeat(filled), "-".repeat(BAR - filled), self.fov, tr(lang, mark));
        }
        if row == LENS {
            let mark = state_mark(vfx::lens_flare_state());
            return format!("{cursor} {:<LABEL$} < {} >{}", tr(lang, LENS_LABEL), tr(lang, if self.lens_off { "OFF" } else { "ON" }), tr(lang, mark));
        }
        if row == VIGNETTE {
            let mark = state_mark(vfx::vignette_state());
            return format!("{cursor} {:<LABEL$} < {} >{}", tr(lang, VIGNETTE_LABEL), tr(lang, if self.vignette_off { "OFF" } else { "ON" }), tr(lang, mark));
        }
        if row == DOF {
            let mark = match vfx::dof_state() {
                State::Active | State::Missing if vfx::dof_pending() => NEXT_START,
                State::Active | State::Missing => "",
                s => state_mark(s),
            };
            return format!("{cursor} {:<LABEL$} < {} >{}", tr(lang, DOF_LABEL), tr(lang, if self.dof_off { "OFF" } else { "ON" }), tr(lang, mark));
        }
        if row == HIDDEN {
            let mark = state_mark(vfx::hidden_state());
            return format!("{cursor} {:<LABEL$} < {} >{}", tr(lang, HIDDEN_LABEL), tr(lang, if self.hidden_on { "ON" } else { "OFF" }), tr(lang, mark));
        }
        if row == NAMES {
            return format!("{cursor} {}", tr(lang, NAMES_LABEL));
        }
        if row == WEATHER {
            let mark = state_mark(vfx::weather_state());
            return format!("{cursor} {:<LABEL$} < {} >{}", tr(lang, WEATHER_LABEL), tr(lang, if self.weather_on { "ON" } else { "OFF" }), tr(lang, mark));
        }
        if row == MANUAL {
            let picked = if self.pick != self.applied() { " *" } else { "" };
            return format!("{cursor} {:<LABEL$} < {} >{picked}{}", tr(lang, MANUAL_LABEL), tr(lang, WEATHER_NAMES[self.pick]), tr(lang, manual_mark()));
        }
        if row == CHANGE {
            return format!("{cursor} {:<LABEL$} < {} >", tr(lang, CHANGE_LABEL), tr(lang, CHANGE_NAMES[self.change]));
        }
        if row == self.header() {
            return format!("{cursor} {ADVANCED}");
        }
        if let Some(i) = self.adv_of(row) {
            let a: &Advanced = &gs::ADVANCED[i];
            let mark = if self.adv_now[i] != self.adv_read[i] { " *" } else { "" };
            let default = if self.adv_now[i].is_none() { tr(lang, " (DEFAULT)") } else { String::new() };
            return format!("{cursor} {:<LABEL$} < {} >{mark}{default}", tr(lang, a.label), tr(lang, gs::LEVELS[usize::from(self.level(i))]));
        }
        let Some(i) = self.spec_of(row) else {
            let a = row - self.header() - 1 - gs::ADVANCED.len();
            return if a == PERSISTENT {
                format!("{cursor} {:<LABEL$}   < {} >", tr(lang, ACTIONS[a]), tr(lang, if self.persistent { "ON" } else { "OFF" }))
            } else {
                format!("{cursor} {}", tr(lang, ACTIONS[a]))
            };
        };
        let spec = self.specs[i];
        let value = &self.values[i];
        let mark = if *value != self.read[i] { " *" } else { "" };
        if row == self.at
            && let Some(typed) = &self.input
        {
            return format!("{cursor} {:<LABEL$} {}: {typed}_", tr(lang, spec.label), tr(lang, "INPUT"));
        }
        match gs::fraction(spec.kind, value) {
            None if spec.kind == Kind::Bool => format!("{cursor} {:<LABEL$} < {} >{mark}", tr(lang, spec.label), tr(lang, shown(spec.kind, value))),
            filled => {
                let filled = filled.map_or(0, |f| (f * BAR as f64).round() as usize);
                format!("{cursor} {:<LABEL$} [{}{}] {value}{mark}", tr(lang, spec.label), "=".repeat(filled), "-".repeat(BAR - filled))
            }
        }
    }

    /// What is known of the range of the option picked (`game_settings::Bound`), in English: where it
    /// comes from, then what is not certain of it. None for a switch.
    pub(super) fn range_notes(&self) -> Vec<String> {
        if let Some(i) = self.adv() {
            let a = &gs::ADVANCED[i];
            let mut out = Vec::new();
            if self.adv_now[i].is_none() {
                out.push(NOT_IN_FILE.to_owned());
            }
            if a.guessed {
                out.push("NAME GUESSED (ITS HASH MATCHES)".to_owned());
            }
            out.push(match a.max {
                Some(max) => format!("LEVELS AS THE GAME'S PROGRAM DEFINES THEM: {} TO {}", gs::LEVELS[usize::from(a.min)], gs::LEVELS[usize::from(max)]),
                None => "THE GAME'S PROGRAM GIVES NO LEVELS: ALL SIX OFFERED".to_owned(),
            });
            return out;
        }
        let Some(spec) = self.spec().map(|i| self.specs[i]) else { return Vec::new() };
        let Some((min, max)) = spec.kind.range().filter(|_| spec.kind != Kind::Bool) else { return Vec::new() };
        let b = spec.bound;
        let mut out = vec![if b.known {
            format!("RANGE AS THE GAME'S PROGRAM DEFINES IT: {} TO {}", number(min), number(max))
        } else {
            "RANGE ASSUMED: THE GAME'S PROGRAM GIVES NONE".to_owned()
        }];
        let mut notes: Vec<String> = Vec::new();
        if b.min_likely_zero {
            notes.push("MINIMUM LIKELY 0, NOT CERTAIN".to_owned());
        }
        if b.step_ours && b.known {
            notes.push("SLIDER STEP OURS".to_owned());
        }
        if let Some(title_min) = b.title_min {
            notes.push(format!("THE GAME'S DEFAULT IS BELOW ITS MINIMUM {}", number(title_min)));
        }
        if b.two_records {
            notes.push("TWO RECORDS IN THE PROGRAM, MAXIMUM 1 OR 4".to_owned());
        }
        out.extend(notes);
        out
    }

    /// The bilingual note of the line picked (an ADVANCED setting's: its own sentence, then what
    /// all of them say).
    pub(super) fn help(&self) -> [std::borrow::Cow<'static, str>; 2] {
        use std::borrow::Cow;
        if let Some(i) = self.adv() {
            let [de, en] = gs::ADVANCED[i].help;
            return [Cow::Owned(format!("{de} {}", HELP_ADVANCED_ROW[0])), Cow::Owned(format!("{en} {}", HELP_ADVANCED_ROW[1]))];
        }
        let fixed = match self.action() {
            None if self.at == FOV => HELP_FOV,
            None if self.at == LENS => HELP_LENS,
            None if self.at == VIGNETTE => HELP_VIGNETTE,
            None if self.at == DOF => HELP_DOF,
            None if self.at == HIDDEN => HELP_HIDDEN,
            None if self.at == NAMES => HELP_NAMES,
            None if self.at == WEATHER => HELP_WEATHER,
            None if self.at == MANUAL => HELP_MANUAL,
            None if self.at == CHANGE => HELP_CHANGE,
            None if self.at == self.header() => HELP_ADVANCED,
            None => self.spec().map_or(HELP_BACK, |i| self.specs[i].help),
            Some(SAVE) => HELP_SAVE,
            Some(PERSISTENT) => HELP_PERSISTENT,
            Some(RESET_ADVANCED) => HELP_RESET_ADVANCED,
            Some(_) => HELP_BACK,
        };
        fixed.map(Cow::Borrowed)
    }

    /// The three English lines under the list: the range and how to change it.
    fn about(&self) -> [String; 3] {
        let fixed = |a: [&str; 3]| a.map(str::to_owned);
        if let Some(i) = self.adv() {
            return fixed(if self.adv_now[i].is_none() { ABOUT_ADVANCED_DEFAULT } else { ABOUT_ADVANCED_IN_FILE });
        }
        let own = |s: State, about: [&str; 3]| fixed(if matches!(s, State::Active | State::Missing) { about } else { ABOUT_NOT_ACTIVE });
        match self.action() {
            Some(SAVE) => fixed(ABOUT_SAVE),
            Some(PERSISTENT) => fixed(ABOUT_PERSISTENT),
            Some(RESET_ADVANCED) => fixed(ABOUT_RESET_ADVANCED),
            Some(_) => fixed(ABOUT_BACK),
            None if self.at == FOV => own(vfx::fov_state(), ABOUT_FOV),
            None if self.at == LENS => own(vfx::lens_flare_state(), ABOUT_LENS),
            None if self.at == VIGNETTE => own(vfx::vignette_state(), ABOUT_VIGNETTE),
            None if self.at == DOF => own(vfx::dof_state(), ABOUT_DOF),
            None if self.at == HIDDEN => own(vfx::hidden_state(), ABOUT_HIDDEN),
            None if self.at == NAMES => fixed(ABOUT_NAMES),
            None if self.at == WEATHER => own(vfx::weather_state(), ABOUT_WEATHER),
            None if self.at == MANUAL => own(vfx::manual_state(), ABOUT_MANUAL),
            None if self.at == CHANGE => fixed(ABOUT_CHANGE),
            None if self.at == self.header() => fixed(ABOUT_ADVANCED),
            None => {
                let i = self.spec().unwrap_or_default();
                let spec = self.specs[i];
                match spec.kind {
                    Kind::Bool => [
                        format!("{}: NOW {}", spec.key.rsplit('/').next().unwrap_or(spec.key), self.values[i]).to_ascii_uppercase(),
                        "LEFT/RIGHT OR ENTER TURNS IT ON OR OFF.".to_owned(),
                        "SAVE WRITES IT FOR THE NEXT START OF THE GAME.".to_owned(),
                    ],
                    Kind::Int { min, max, step } => [
                        format!("RANGE {min} TO {max}, SLIDER STEP {step}. WHOLE NUMBER."),
                        "LEFT/RIGHT MOVES THE SLIDER. ENTER: TYPE A VALUE,".to_owned(),
                        if spec.kind.negative() { "DIGITS AND A MINUS FIRST. NO POINT." } else { "DIGITS ONLY. NO POINT, NO MINUS." }.to_owned(),
                    ],
                    Kind::Float { min, max, step } => [
                        format!("RANGE {} TO {}, SLIDER STEP {}. DECIMAL.", number(min), number(max), number(step)),
                        "LEFT/RIGHT MOVES THE SLIDER. ENTER: TYPE A VALUE, WITH".to_owned(),
                        if spec.kind.negative() { "A POINT (NO COMMA), A MINUS FIRST IF BELOW ZERO." } else { "A POINT FOR DECIMALS (NO COMMA). NOT BELOW ZERO." }.to_owned(),
                    ],
                }
            }
        }
    }

    /// The box's lines in `lang`: the title, keys, a blank, the rows (`rows` of them), a blank,
    /// the about lines (with `help`: the description area, `help::area`, with the title's default,
    /// the value now and what is known of the range), and the note.
    pub(super) fn lines(&self, lang: Lang, help: bool, note: &str, rows: usize) -> Vec<String> {
        let text: Vec<String> = (0..self.rows()).map(|r| self.row(lang, r)).collect();
        let mut out = vec![tr(lang, TITLE), tr(lang, KEYS), String::new()];
        out.extend(super::window(&text, self.at, rows));
        out.push(String::new());
        if help {
            // The title's own default and the value now, then what is known of the range.
            let value = match self.adv() {
                Some(i) => Some(format!("DEFAULT: {}  NOW: {}", gs::LEVELS[usize::from(gs::ADVANCED[i].default)], gs::LEVELS[usize::from(self.level(i))])),
                None if self.at == FOV => {
                    let two = |v: f64| format!("{v:.2}");
                    Some(format!("DEFAULT: {}  NOW: {}", two(vfx::FOV_DEFAULT), two(self.fov)))
                }
                None if self.at == LENS => Some(format!("DEFAULT: {}  NOW: {}", "ON", if self.lens_off { "OFF" } else { "ON" })),
                None if self.at == VIGNETTE => Some(format!("DEFAULT: {}  NOW: {}", "ON", if self.vignette_off { "OFF" } else { "ON" })),
                None if self.at == DOF => Some(format!("DEFAULT: {}  NOW: {}", "ON", if self.dof_off { "OFF" } else { "ON" })),
                None if self.at == HIDDEN => Some(format!("DEFAULT: {}  NOW: {}", "OFF", if self.hidden_on { "ON" } else { "OFF" })),
                None if self.at == WEATHER => Some(format!("DEFAULT: {}  NOW: {}", "OFF", if self.weather_on { "ON" } else { "OFF" })),
                None if self.at == MANUAL => Some(format!("DEFAULT: {}  NOW: {}", WEATHER_NAMES[0], WEATHER_NAMES[self.applied()])),
                None if self.at == CHANGE => Some(format!("DEFAULT: {}  NOW: {}", CHANGE_NAMES[0], CHANGE_NAMES[self.change])),
                None => self.spec().map(|i| (self.specs[i], i)).map(|(spec, i)| format!("DEFAULT: {}  NOW: {}", shown(spec.kind, spec.default), shown(spec.kind, &self.values[i]))),
            }
            .map(|l| tr(lang, &l).chars().take(super::COLUMNS as usize).collect());
            let notes: Vec<String> = self.range_notes().iter().map(|l| tr(lang, l).chars().take(super::COLUMNS as usize).collect()).collect();
            let [de, en] = self.help();
            out.extend(super::help::area(lang, value, Some(notes), [&de, &en]));
        } else {
            let about = self.about();
            out.extend(i18n::about(lang, &about.each_ref().map(String::as_str)));
        }
        out.push(tr(lang, if note.is_empty() { NOTE } else { note }).chars().take(super::COLUMNS as usize).collect());
        out
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    /// A settings file of the game's shape.
    pub(in super::super) const FILE: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\r\n\r\n<rage__fwSystemSettingsCollection>\r\n  <graphics>\r\n    <gamma value=\"15\" />\r\n  </graphics>\r\n  <advancedGraphics>\r\n    <grassLod value=\"1.000000\" />\r\n    <motionBlur value=\"true\" />\r\n    <manualMipBias value=\"0.000000\" />\r\n  </advancedGraphics>\r\n  <video>\r\n    <uiOverlay value=\"false\" />\r\n  </video>\r\n</rage__fwSystemSettingsCollection>\r\n";

    fn page(dir: &std::path::Path) -> Page {
        let path = dir.join("settings.xml");
        std::fs::write(&path, FILE).unwrap();
        Page::of(path, FILE.to_owned(), Some(dir.join(gs::KEPT))).unwrap()
    }

    /// The row of the file's option `key` (after our VIEW lines).
    fn at(p: &Page, key: &str) -> usize {
        OWN + p.specs.iter().position(|s| s.key == key).unwrap()
    }

    fn typing(p: &mut Page, text: &str) -> Option<String> {
        let mut last = None;
        for c in text.chars() {
            let vk = match c {
                '0'..='9' => c as u16,
                '-' => VK_OEM_MINUS,
                '.' => VK_OEM_PERIOD,
                ',' => VK_OEM_COMMA,
                _ => unreachable!(),
            };
            last = p.key(vk).note.or(last);
        }
        last
    }

    /// With HELP on, the line picked says the title's default and the value now, where the range
    /// comes from, and what of it is not certain, in the language picked.
    #[test]
    fn help_says_the_default_and_where_the_range_comes_from() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = page(dir.path());
        p.at = at(&p, "advancedGraphics/grassLod");
        assert_eq!(p.specs[p.at - OWN].kind.range(), Some((0.5, 1.4)));
        let lines = p.lines(Lang::En, true, "", 20);
        assert!(lines.iter().any(|l| l == "DEFAULT: 1.000000  NOW: 1.000000"), "{lines:?}");
        assert!(lines.iter().any(|l| l == "RANGE AS THE GAME'S PROGRAM DEFINES IT: 0.5 TO 1.4"), "{lines:?}");
        let lines = p.lines(Lang::De, true, "", 20);
        assert!(lines.iter().any(|l| l == "STANDARD: 1.000000  JETZT: 1.000000"), "{lines:?}");
        assert!(lines.iter().any(|l| l == "BEREICH LAUT SPIELPROGRAMM: 0.5 BIS 1.4"), "{lines:?}");
        // Gamma: the title's minimum was a zeroed value.
        p.at = at(&p, "graphics/gamma");
        assert!(p.lines(Lang::En, true, "", 20).iter().any(|l| l == "MINIMUM LIKELY 0, NOT CERTAIN"));
        // A switch: its default as ON or OFF, no range.
        p.at = at(&p, "advancedGraphics/motionBlur");
        let lines = p.lines(Lang::De, true, "", 20);
        assert!(lines.iter().any(|l| l == "STANDARD: AN  JETZT: AN") && !lines.iter().any(|l| l.starts_with("BEREICH")), "{lines:?}");
    }

    /// ADVANCED: a setting not in the file shows the title's default; SAVE writes only the one
    /// changed, into its group; PERSISTENT keeps it; RESET ADVANCED takes it out of the file and
    /// the kept values, and the file is as before.
    #[test]
    fn advanced_settings_are_added_only_when_changed_and_reset_takes_them_out() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = page(dir.path());
        let texture = gs::ADVANCED.iter().position(|a| a.key == "graphics/textureQuality").unwrap();
        p.at = p.header() + 1 + texture;
        assert!(p.row(Lang::En, p.at).starts_with("> TEXTURE QUALITY") && p.row(Lang::En, p.at).ends_with("< LOW > (DEFAULT)"), "{}", p.row(Lang::En, p.at));
        assert!(p.row(Lang::De, p.at).ends_with("< NIEDRIG > (STANDARD)"), "{}", p.row(Lang::De, p.at));
        assert_eq!(p.row(Lang::En, p.header()), "  ADVANCED");
        assert!(p.lines(Lang::En, true, "", 20).iter().any(|l| l == NOT_IN_FILE));
        // Ultra: a level on from Low, Low, Medium, High, Ultra.
        for _ in 0..3 {
            p.key(VK_RIGHT);
        }
        assert!(p.row(Lang::En, p.at).ends_with("< ULTRA > *"), "{}", p.row(Lang::En, p.at));
        p.at = p.header() + 1 + gs::ADVANCED.len() + PERSISTENT;
        p.key(VK_RETURN);
        p.at = p.header() + 1 + gs::ADVANCED.len() + SAVE;
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("1 SAVED. APPLIES AT THE NEXT START OF THE GAME"));
        let saved = std::fs::read_to_string(dir.path().join("settings.xml")).unwrap();
        assert_eq!(saved, FILE.replace("    <gamma value=\"15\" />\r\n", "    <gamma value=\"15\" />\r\n    <textureQuality value=\"3\" />\r\n"));
        // Only the one changed: no other ADVANCED setting in the file.
        assert!(gs::ADVANCED.iter().filter(|a| saved.contains(&format!("<{} ", a.key.rsplit('/').next().unwrap()))).count() == 1);
        assert!(Kept::read(&dir.path().join(gs::KEPT)).values.contains(&("graphics/textureQuality".to_owned(), "3".to_owned())));
        p.at = p.header() + 1 + texture;
        assert!(p.row(Lang::En, p.at).ends_with("< ULTRA >"), "{}", p.row(Lang::En, p.at));
        // RESET ADVANCED: the file as it was, the kept value gone.
        p.at = p.header() + 1 + gs::ADVANCED.len() + RESET_ADVANCED;
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("1 ADVANCED SETTINGS TAKEN OUT OF SETTINGS.XML"));
        assert_eq!(std::fs::read_to_string(dir.path().join("settings.xml")).unwrap(), FILE);
        assert!(Kept::read(&dir.path().join(gs::KEPT)).values.iter().all(|(k, _)| gs::advanced(k).is_none()));
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("NO ADVANCED SETTING IN SETTINGS.XML"));
        p.at = p.header() + 1 + texture;
        assert!(p.row(Lang::En, p.at).ends_with("< LOW > (DEFAULT)"));
    }

    /// The VIEW lines: at the top, the factor by the slider and typed (a comma, two points, out of
    /// range refused), the lens flares switched; each change is live at once (`view_fx`), and
    /// SAVE and BACK know nothing of them.
    #[test]
    fn the_view_lines_change_live_and_typing_is_strict() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = page(dir.path());
        assert_eq!(p.at, FOV);
        assert!(p.row(Lang::En, FOV).starts_with("> FIELD OF VIEW (FOV)"), "{}", p.row(Lang::En, FOV));
        assert!(p.row(Lang::De, LENS).starts_with("  LINSENREFLEXE"), "{}", p.row(Lang::De, LENS));
        p.fov = 1.0;
        assert_eq!(p.key(VK_RIGHT).note.as_deref(), Some(OWN_SAVED));
        assert!((p.fov - 1.05).abs() < 1e-9 && (vfx::fov_factor() - 1.05).abs() < 1e-6, "{}", p.fov);
        assert!(p.row(Lang::En, FOV).contains("] 1.05"), "{}", p.row(Lang::En, FOV));
        p.key(VK_LEFT);
        p.key(VK_LEFT);
        assert!((p.fov - 0.95).abs() < 1e-9);
        // Typed: strict, as the file's decimals.
        p.key(VK_RETURN);
        assert_eq!(typing(&mut p, "1,"), Some("NO COMMA, USE A POINT".to_owned()));
        assert_eq!(typing(&mut p, "2.."), Some("ONLY ONE POINT".to_owned()));
        assert!(p.row(Lang::En, FOV).ends_with("INPUT: 12._"), "{}", p.row(Lang::En, FOV));
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("NOT A NUMBER"));
        p.key(VK_BACK);
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("ONLY 0.7 TO 1.5"));
        assert!((p.fov - 0.95).abs() < 1e-9, "a refused value changes nothing");
        for _ in 0..2 {
            p.key(VK_BACK);
        }
        typing(&mut p, "1.25");
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some(OWN_SAVED));
        assert!(p.input.is_none() && (p.fov - 1.25).abs() < 1e-9 && (vfx::fov_factor() - 1.25).abs() < 1e-6);
        // At the end of the range the slider stays.
        for _ in 0..10 {
            p.key(VK_RIGHT);
        }
        assert!((p.fov - 1.5).abs() < 1e-9);
        // Lens flares: Enter and Left/Right switch it.
        p.at = LENS;
        let was = p.lens_off;
        p.key(VK_RETURN);
        assert_eq!(p.lens_off, !was);
        assert_eq!(vfx::lens_flare_off(), !was);
        p.key(VK_LEFT);
        assert_eq!(p.lens_off, was);
        // The hidden rows: switched, live into `view_fx`, said where it applies.
        p.at = HIDDEN;
        let was = p.hidden_on;
        assert!(p.row(Lang::En, HIDDEN).starts_with("> UNLOCK HIDDEN SETTINGS"), "{}", p.row(Lang::En, HIDDEN));
        assert!(p.row(Lang::De, HIDDEN).starts_with("> VERSTECKTE EINSTELLUNGEN"), "{}", p.row(Lang::De, HIDDEN));
        // (Which of the two: by the rows' state, which the tests beside this one change.)
        assert!(matches!(p.key(VK_RIGHT).note.as_deref(), Some(HIDDEN_SAVED | HIDDEN_SAVED_NOT_ACTIVE)));
        assert_eq!(hidden_note(State::Active, OWN_SAVED), HIDDEN_SAVED);
        for not_in in [State::NotInstalled, State::Refused, State::Missing] {
            assert_eq!(hidden_note(not_in, OWN_SAVED), HIDDEN_SAVED_NOT_ACTIVE, "{not_in:?}: no word of the game's menu");
        }
        assert_eq!(hidden_note(State::Active, OWN_NOT_SAVED), OWN_NOT_SAVED);
        assert_eq!((p.hidden_on, vfx::hidden_on()), (!was, !was));
        assert!(p.row(Lang::En, HIDDEN).contains(if was { "< OFF >" } else { "< ON >" }), "{}", p.row(Lang::En, HIDDEN));
        p.key(VK_RETURN);
        assert_eq!((p.hidden_on, vfx::hidden_on()), (was, was));
        let lines = p.lines(Lang::En, true, "", 20);
        assert!(lines.iter().any(|l| l == &format!("DEFAULT: OFF  NOW: {}", if was { "ON" } else { "OFF" })), "{lines:?}");
        // Not the file's: nothing to save, leaving does not ask.
        assert!(p.changes().is_empty());
        assert!(p.key(VK_ESCAPE).back);
        vfx::set_fov(1.0);
        vfx::set_lens_flare_off(false);
        vfx::set_hidden(false);
    }

    /// SHOW MENU NAMES, under UNLOCK HIDDEN SETTINGS: Enter asks for the list only while the rows
    /// are shown in the game's menu (on, and found); else the note says why, and the box stays.
    /// Left/Right do nothing there.
    #[test]
    fn show_menu_names_asks_for_the_list_only_with_the_rows_shown() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = page(dir.path());
        p.at = NAMES;
        assert_eq!(p.row(Lang::En, NAMES), "> SHOW MENU NAMES");
        assert_eq!(p.row(Lang::De, NAMES), "> MENÜ-NAMEN ANZEIGEN");
        assert_eq!(NAMES, HIDDEN + 1, "right under the hidden rows' line");
        p.hidden_on = false;
        let off = p.key(VK_RETURN);
        assert!(!off.names && !off.back && off.note.as_deref() == Some(super::super::names::OFF));
        p.hidden_on = true;
        for not_in in [State::NotInstalled, State::Refused, State::Missing] {
            vfx::set_hidden_state(not_in);
            let done = p.key(VK_RETURN);
            assert!(!done.names && done.note.as_deref() == Some(super::super::names::NOT_ACTIVE), "{not_in:?}");
        }
        vfx::set_hidden_state(State::Active);
        let done = p.key(VK_RETURN);
        assert!(done.names && !done.back && done.note.is_none());
        for vk in [VK_LEFT, VK_RIGHT] {
            assert!(!p.key(vk).names);
        }
        assert_eq!(p.at, NAMES);
        assert!(p.lines(Lang::En, false, "", 20).iter().any(|l| l == ABOUT_NAMES[0]));
        assert!(p.lines(Lang::De, true, "", 20).iter().any(|l| l.starts_with("Zeigt rechts am Bildrand")));
        vfx::set_hidden_state(State::NotInstalled);
    }

    /// WEATHER FIX, under SHOW MENU NAMES: off by default, switched by Left/Right and Enter,
    /// live into `view_fx` and saved; LIVE with its hook in, NOT ACTIVE (and said so) without.
    #[test]
    fn the_weather_fix_is_off_by_default_switches_live_and_says_where_it_works() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = page(dir.path());
        assert_eq!(WEATHER, NAMES + 1, "right under SHOW MENU NAMES");
        assert_eq!((MANUAL, CHANGE, OWN), (WEATHER + 1, WEATHER + 2, WEATHER + 3), "then MANUAL WEATHER, WEATHER CHANGE: the last of our lines");
        vfx::set_weather_fix(false);
        p.weather_on = false;
        p.at = WEATHER;
        vfx::set_weather_state(State::Active);
        assert_eq!(p.row(Lang::En, WEATHER), format!("> {:<LABEL$} < OFF > LIVE", "WEATHER FIX"));
        assert!(p.row(Lang::De, WEATHER).starts_with("> WETTER-FIX") && p.row(Lang::De, WEATHER).ends_with("< AUS > LIVE"), "{}", p.row(Lang::De, WEATHER));
        assert_eq!(p.key(VK_RIGHT).note.as_deref(), Some(OWN_SAVED));
        assert!(p.weather_on && vfx::weather_fix_on());
        assert!(p.lines(Lang::En, true, "", 20).iter().any(|l| l == "DEFAULT: OFF  NOW: ON"));
        assert!(p.lines(Lang::En, false, "", 20).iter().any(|l| l == ABOUT_WEATHER[0]));
        assert!(p.lines(Lang::De, true, "", 20).iter().any(|l| l.contains("VI-Patch")));
        p.key(VK_RETURN);
        assert!(!p.weather_on && !vfx::weather_fix_on());
        // Without its hook: said so, on the line, under it and after a change.
        vfx::set_weather_state(State::Refused);
        assert!(p.row(Lang::En, WEATHER).ends_with("< OFF > NOT ACTIVE"), "{}", p.row(Lang::En, WEATHER));
        assert!(p.lines(Lang::En, false, "", 20).iter().any(|l| l == ABOUT_NOT_ACTIVE[0]));
        assert_eq!(p.key(VK_LEFT).note.as_deref(), Some(HIDDEN_SAVED_NOT_ACTIVE));
        assert_eq!(weather_note(State::Active, OWN_NOT_SAVED), OWN_NOT_SAVED);
        // Not the file's: nothing to save.
        assert!(p.changes().is_empty());
        vfx::set_weather_fix(false);
        vfx::set_weather_state(State::NotInstalled);
    }

    /// MANUAL WEATHER: Left/Right pick (round the ends), marked until asked; Enter asks the game
    /// (only with its places found), GAME DECIDES too; the marks follow what became of it.
    /// WEATHER CHANGE steps round and is kept.
    #[test]
    fn manual_weather_picks_asks_and_says_what_became_of_it() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = page(dir.path());
        assert_eq!(WEATHER_NAMES.len(), vfx::WEATHERS.len() + 1);
        let _ = vfx::take_asked();
        vfx::set_weather_now(None);
        vfx::set_manual_outcome(vfx::Manual::Game);
        p.pick = 0;
        p.at = MANUAL;
        vfx::set_manual_state(State::Refused);
        assert!(p.row(Lang::En, MANUAL).ends_with("< GAME DECIDES > NOT ACTIVE"), "{}", p.row(Lang::En, MANUAL));
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some(MANUAL_NOT_ACTIVE));
        assert_eq!(vfx::take_asked(), None, "nothing asked without the places");
        vfx::set_manual_state(State::Active);
        assert!(p.row(Lang::De, MANUAL).starts_with("> WETTER MANUELL") && p.row(Lang::De, MANUAL).ends_with("< SPIEL ENTSCHEIDET > LIVE"), "{}", p.row(Lang::De, MANUAL));
        p.key(VK_LEFT);
        assert_eq!(WEATHER_NAMES[p.pick], "HURRICANE");
        let rain = WEATHER_NAMES.iter().position(|n| *n == "RAIN").unwrap();
        p.pick = rain;
        assert_eq!(vfx::WEATHERS[rain - 1], "AM_Rain");
        assert!(p.row(Lang::En, MANUAL).ends_with("< RAIN > * LIVE"), "{}", p.row(Lang::En, MANUAL));
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some(MANUAL_ASKED));
        assert_eq!(vfx::take_asked(), Some(Some(rain - 1)));
        assert!(p.row(Lang::En, MANUAL).ends_with(" WAITING"), "{}", p.row(Lang::En, MANUAL));
        // What the hook says then.
        vfx::set_weather_now(Some(rain - 1));
        vfx::set_manual_outcome(vfx::Manual::Held);
        assert!(p.row(Lang::En, MANUAL).ends_with("< RAIN > HELD"), "{}", p.row(Lang::En, MANUAL));
        assert!(p.row(Lang::De, MANUAL).ends_with("< REGEN > FEST"), "{}", p.row(Lang::De, MANUAL));
        assert!(p.lines(Lang::En, true, "", 20).iter().any(|l| l == "DEFAULT: GAME DECIDES  NOW: RAIN"));
        assert!(p.lines(Lang::De, true, "", 20).iter().any(|l| l == "STANDARD: SPIEL ENTSCHEIDET  JETZT: REGEN"));
        for m in [vfx::Manual::Changing, vfx::Manual::Mission, vfx::Manual::NotThere, vfx::Manual::Ended, vfx::Manual::Waiting] {
            vfx::set_manual_outcome(m);
            assert!(!p.row(Lang::De, MANUAL).is_empty());
        }
        // GAME DECIDES: asked as a letting go.
        p.pick = 0;
        p.key(VK_RETURN);
        assert_eq!(vfx::take_asked(), Some(None));
        // WEATHER CHANGE.
        p.at = CHANGE;
        p.change = 0;
        assert!(p.row(Lang::De, CHANGE).starts_with("> WETTERWECHSEL") && p.row(Lang::De, CHANGE).ends_with("< SOFORT >"), "{}", p.row(Lang::De, CHANGE));
        assert_eq!(p.key(VK_RIGHT).note.as_deref(), Some(CHANGE_SAVED));
        assert_eq!(vfx::weather_change(), 10);
        p.key(VK_LEFT);
        p.key(VK_LEFT);
        assert_eq!(vfx::weather_change(), 60);
        assert!(p.row(Lang::En, CHANGE).ends_with("< OVER 60 SECONDS >"));
        assert!(p.changes().is_empty());
        vfx::set_weather_change(0);
        vfx::set_weather_now(None);
        vfx::set_manual_outcome(vfx::Manual::Game);
        vfx::set_manual_state(State::NotInstalled);
    }

    /// VIGNETTE switches live, as LENS FLARES; DEPTH OF FIELD is saved for the next start and says
    /// NEXT START while what is asked is not what this run has; either says NOT ACTIVE without its
    /// place in the game's code.
    #[test]
    fn the_vignette_is_live_and_the_depth_of_field_waits_for_the_next_start() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = page(dir.path());
        vfx::set_vignette_off(false);
        vfx::set_dof_off(false);
        vfx::set_dof_off_now(false);
        vfx::set_vignette_state(State::Active);
        vfx::set_dof_state(State::Active);
        p.vignette_off = false;
        p.dof_off = false;
        p.at = VIGNETTE;
        assert!(p.row(Lang::En, VIGNETTE).starts_with("> VIGNETTE") && p.row(Lang::En, VIGNETTE).ends_with("< ON > LIVE"), "{}", p.row(Lang::En, VIGNETTE));
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some(OWN_SAVED));
        assert!(p.vignette_off && vfx::vignette_off());
        assert!(p.row(Lang::De, VIGNETTE).ends_with("< AUS > LIVE"), "{}", p.row(Lang::De, VIGNETTE));
        p.key(VK_LEFT);
        assert!(!p.vignette_off && !vfx::vignette_off());

        p.at = DOF;
        assert!(p.row(Lang::De, DOF).starts_with("> TIEFENUNSCHÄRFE (DOF)") && p.row(Lang::De, DOF).ends_with("< AN >"), "{}", p.row(Lang::De, DOF));
        assert_eq!(p.key(VK_RIGHT).note.as_deref(), Some(DOF_SAVED));
        assert!(p.dof_off && vfx::dof_off() && vfx::dof_pending());
        assert!(p.row(Lang::En, DOF).ends_with("< OFF > NEXT START"), "{}", p.row(Lang::En, DOF));
        assert!(p.row(Lang::De, DOF).ends_with("< AUS > NÄCHSTER START"), "{}", p.row(Lang::De, DOF));
        assert!(p.lines(Lang::En, true, "", 20).iter().any(|l| l == "DEFAULT: ON  NOW: OFF"));
        // As this run has it: no mark.
        vfx::set_dof_off_now(true);
        assert!(p.row(Lang::En, DOF).ends_with("< OFF >"), "{}", p.row(Lang::En, DOF));
        p.key(VK_RETURN);
        assert!(p.row(Lang::En, DOF).ends_with("< ON > NEXT START"), "{}", p.row(Lang::En, DOF));
        // Without the place in the game's code.
        vfx::set_dof_state(State::Refused);
        vfx::set_vignette_state(State::Refused);
        assert!(p.row(Lang::En, DOF).ends_with(" NOT ACTIVE") && p.row(Lang::En, VIGNETTE).ends_with(" NOT ACTIVE"));
        assert!(p.lines(Lang::En, false, "", 20).iter().any(|l| l == ABOUT_NOT_ACTIVE[0]));
        // Not the file's: nothing to save.
        assert!(p.changes().is_empty());
        vfx::set_dof_off(false);
        vfx::set_dof_off_now(false);
        vfx::set_vignette_state(State::NotInstalled);
        vfx::set_dof_state(State::NotInstalled);
    }

    /// Without settings.xml the page opens for the VIEW lines; SAVE says why it cannot.
    #[test]
    fn without_the_games_file_the_view_lines_still_work() {
        let mut p = Page::without_file("NO SETTINGS.XML YET: THE GAME WRITES IT WHEN IT SAVES");
        assert!(p.specs.is_empty());
        assert_eq!(p.header(), OWN);
        p.at = p.header() + 1 + gs::ADVANCED.len() + SAVE;
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("NO SETTINGS.XML YET: THE GAME WRITES IT WHEN IT SAVES"));
        p.at = LENS;
        assert!(p.row(Lang::En, LENS).starts_with("> LENS FLARES"));
        for help in [false, true] {
            for at in 0..p.rows() {
                p.at = at;
                assert!(!p.lines(Lang::De, help, "", 20).is_empty());
            }
        }
    }

    #[test]
    fn the_launchers_values_are_not_offered() {
        let dir = tempfile::tempdir().unwrap();
        let p = page(dir.path());
        assert_eq!(p.specs.iter().map(|s| s.key).collect::<Vec<_>>(), ["graphics/gamma", "advancedGraphics/grassLod", "advancedGraphics/motionBlur", "advancedGraphics/manualMipBias"]);
    }

    #[test]
    fn sliders_switches_and_typing_change_values_and_save_writes_them() {
        let dir = tempfile::tempdir().unwrap();
        let mut p = page(dir.path());
        let (gamma, grass, blur, mip) = (at(&p, "graphics/gamma"), at(&p, "advancedGraphics/grassLod"), at(&p, "advancedGraphics/motionBlur"), at(&p, "advancedGraphics/manualMipBias"));
        // A slider step, and a switch.
        p.at = grass;
        p.key(VK_LEFT);
        assert_eq!(p.values[grass - OWN], "0.900000");
        assert!(p.row(Lang::En, grass).contains("[====------] 0.900000 *"), "{}", p.row(Lang::En, grass));
        p.at = blur;
        p.key(VK_RETURN);
        assert_eq!(p.values[blur - OWN], "false");
        // Typing: a comma, a second point and a minus are refused, a value out of range too.
        p.at = mip;
        p.key(VK_RETURN);
        assert_eq!(typing(&mut p, "-1,"), Some("NO COMMA, USE A POINT".to_owned()));
        assert_eq!(typing(&mut p, ".5."), Some("ONLY ONE POINT".to_owned()));
        assert_eq!(p.input.as_deref(), Some("-1.5"));
        assert!(p.row(Lang::En, mip).ends_with("INPUT: -1.5_"), "{}", p.row(Lang::En, mip));
        assert!(p.key(VK_RETURN).note.is_none());
        assert_eq!(p.values[mip - OWN], "-1.500000");
        p.at = gamma;
        p.key(VK_RETURN);
        assert_eq!(typing(&mut p, "-"), Some("NO MINUS HERE".to_owned()));
        assert_eq!(typing(&mut p, "1."), Some("WHOLE NUMBER, NO POINT".to_owned()));
        typing(&mut p, "99");
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("ONLY 0 TO 30"));
        assert_eq!(p.values[gamma - OWN], "15");
        assert_eq!(p.input.as_deref(), Some("199"));
        for _ in 0..3 {
            p.key(VK_BACK);
        }
        typing(&mut p, "20");
        p.key(VK_RETURN);
        assert_eq!(p.values[gamma - OWN], "20");
        // Leaving unsaved asks once.
        p.at = p.header() + 1 + gs::ADVANCED.len() + BACK;
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some(LEAVE));
        p.at = p.header() + 1 + gs::ADVANCED.len() + SAVE;
        let note = p.key(VK_RETURN).note.unwrap();
        assert_eq!(note, "4 SAVED. APPLIES AT THE NEXT START OF THE GAME");
        let want = FILE
            .replace("<gamma value=\"15\"", "<gamma value=\"20\"")
            .replace("<grassLod value=\"1.000000\"", "<grassLod value=\"0.900000\"")
            .replace("<motionBlur value=\"true\"", "<motionBlur value=\"false\"")
            .replace("<manualMipBias value=\"0.000000\"", "<manualMipBias value=\"-1.500000\"");
        assert_eq!(std::fs::read_to_string(dir.path().join("settings.xml")).unwrap(), want);
        assert_eq!(std::fs::read_to_string(dir.path().join(gs::BACKUP)).unwrap(), FILE);
        // Kept, but off until PERSISTENT is turned on.
        let kept = Kept::read(&dir.path().join(gs::KEPT));
        assert!(!kept.on);
        assert_eq!(kept.values.len(), 4);
        p.at = p.header() + 1 + gs::ADVANCED.len() + PERSISTENT;
        p.key(VK_RIGHT);
        assert!(Kept::read(&dir.path().join(gs::KEPT)).on);
        assert!(p.row(Lang::En, p.at).ends_with("< ON >"));
        // Saved: leaving does not ask.
        assert!(p.key(VK_ESCAPE).back);
    }
}
