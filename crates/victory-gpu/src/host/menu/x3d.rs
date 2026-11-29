//! X3D OPTION (F1): which AMD processor with 3D V-Cache this is, and whether the threads a frame
//! waits for are moved to its CCD with the V-Cache (`crate::cpu_affinity`, `VICTORY_X3D`,
//! `VICTORY_X3D_CPUS`). A list to pick from: OFF (the default, nothing changes), AUTOMATIC, every
//! model, MANUAL (logical processors typed, checked strictly; Left/Right offers each level-3 group
//! this PC has). A pick is saved at once into the settings file and applies at the next start.
//!
//! The description area says what this PC has (its processor's name and its level-3 caches, from
//! Windows) and, for a model with one CCD (a 5800X3D, say), plainly that the option does nothing
//! there: all its cores have the cache already.

use std::path::PathBuf;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_BACK, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP};

use super::i18n::{Lang, tr};
use super::pages::{self, Done};
use super::store;
use crate::cpu_affinity::{self as ca, MODELS, Model};

/// The main page's line that opens this page: a setting of one value, never saved.
pub(super) const VAR: &str = "VICTORY_MENU_X3D_OPTION";
const X3D: &str = "VICTORY_X3D";
const CPUS: &str = "VICTORY_X3D_CPUS";

pub(super) const ABOUT_ITEM: [&str; 3] = [
    "ENTER OPENS THE LIST OF AMD X3D PROCESSORS: ON ONE WITH",
    "V-CACHE ON ONE OF TWO CCDS, HOT THREADS MOVE THERE. OFF",
    "CHANGES NOTHING. APPLIES AT THE NEXT START.",
];

#[rustfmt::skip]
pub(super) const HELP_ITEM: [&str; 2] = [
    "Enter öffnet die Liste aller AMD-Prozessoren mit 3D V-Cache. Hat deiner zwei CCDs und den Cache nur auf einem (etwa 7950X3D, 9950X3D), laufen die Threads, auf die jedes Bild wartet, auf dem CCD mit Cache, wie die wichtigsten Akten in die Schublade direkt am Schreibtisch legen. Bei einem CCD (5800X3D, 7800X3D, 9800X3D) hat jeder Kern den Cache schon: keine Wirkung. Standard AUS. Wirkt beim nächsten Start.",
    "Enter opens the list of every AMD processor with 3D V-Cache. If yours has two CCDs and the cache on one only (a 7950X3D, 9950X3D), the threads each frame waits for run on the CCD with the cache, like keeping the most used files in the drawer right at your desk. With one CCD (5800X3D, 7800X3D, 9800X3D) every core has the cache already: no effect. Default OFF. Applies at the next start."];

const TITLE: &str = "X3D OPTION (AMD 3D V-CACHE)                ESC GOES BACK";
const KEYS: &str = "UP/DOWN PICK  ENTER CHOOSES  LEFT/RIGHT: L3 GROUP (MANUAL)";
const IDLE: &str = "[X] = CHOSEN. SAVED AT ONCE, APPLIES AT THE NEXT START";

/// What the page's words are in German (`i18n::tr` reads them beside its own table).
#[rustfmt::skip]
pub(super) const WORDS: &[(&str, &str)] = &[
    ("X3D OPTION (AMD 3D V-CACHE)                ESC GOES BACK", "X3D-OPTION (AMD 3D V-CACHE)             ESC GEHT ZURÜCK"),
    ("UP/DOWN PICK  ENTER CHOOSES  LEFT/RIGHT: L3 GROUP (MANUAL)", "HOCH/RUNTER WÄHLT  ENTER NIMMT  LINKS/RECHTS: L3 (MANUELL)"),
    ("[X] = CHOSEN. SAVED AT ONCE, APPLIES AT THE NEXT START", "[X] = GEWÄHLT. SOFORT GESPEICHERT, WIRKT BEIM NÄCHSTEN START"),
    ("OFF (DEFAULT: NOTHING CHANGES)", "AUS (STANDARD: NICHTS ÄNDERT SICH)"),
    ("AUTOMATIC (WINDOWS SAYS WHICH CCD)", "AUTOMATISCH (WINDOWS SAGT, WELCHER CCD)"),
    ("MANUAL: CPUS {}", "MANUELL: CPUS {}"),
    ("MANUAL: ENTER TYPES CPUS", "MANUELL: ENTER, DANN CPUS TIPPEN"),
    ("MANUAL: CPUS {}_", "MANUELL: CPUS {}_"),
    ("2 CCD, PINS", "2 CCD, PINNT"),
    ("1 CCD, NO EFFECT", "1 CCD, OHNE WIRKUNG"),
    ("BOTH CACHED, NO EFFECT", "BEIDE MIT CACHE, OHNE WIRKUNG"),
    ("(THIS PC)", "(DIESER PC)"),
    ("THIS PC: {}", "DIESER PC: {}"),
    ("PROCESSOR NOT KNOWN", "PROZESSOR UNBEKANNT"),
    ("L3: {}", "L3: {}"),
    ("ONE L3 OVER ALL {} CPUS: NOTHING TO MOVE", "EIN L3 ÜBER ALLE {} CPUS: NICHTS ZU VERSCHIEBEN"),
    ("THIS START: {}", "DIESER START: {}"),
    ("AUTOMATIC", "AUTOMATISCH"),
    ("MANUAL", "MANUELL"),
    ("MANUAL {}", "MANUELL {}"),
    ("X3D OFF. APPLIES AT THE NEXT START", "X3D AUS. WIRKT BEIM NÄCHSTEN START"),
    ("X3D: {}. APPLIES AT THE NEXT START", "X3D: {}. WIRKT BEIM NÄCHSTEN START"),
    ("TYPE CPUS (0-7,16-23), ENTER SETS, ESC CANCELS", "CPUS TIPPEN (0-7,16-23), ENTER ÜBERNIMMT, ESC BRICHT AB"),
    ("FEWER THAN ALL CPUS, ELSE NOTHING MOVES", "WENIGER ALS ALLE CPUS, SONST BEWEGT SICH NICHTS"),
    ("NO L3 GROUPS KNOWN ON THIS PC", "KEINE L3-GRUPPEN AUF DIESEM PC BEKANNT"),
    // A list typed and refused (`cpu_affinity::CpuReject::say`).
    ("EMPTY: TYPE CPU NUMBERS", "LEER: ERST CPU-NUMMERN TIPPEN"),
    ("ONLY DIGITS, COMMA AND MINUS", "NUR ZIFFERN, KOMMA UND MINUS"),
    ("A COMMA OR MINUS WITHOUT A NUMBER", "KOMMA ODER MINUS OHNE ZAHL"),
    ("A RANGE GOES UP: 0-7, NOT 7-0", "EIN BEREICH STEIGT: 0-7, NICHT 7-0"),
    ("ONLY CPUS 0 TO {}", "NUR CPUS 0 BIS {}"),
    ("A CPU TWICE", "EINE CPU DOPPELT"),
];

/// The three lines under the list on the main page, in German (`i18n::about`).
#[rustfmt::skip]
pub(super) const ABOUT: &[(&str, &str)] = &[
    ("ENTER OPENS THE LIST OF AMD X3D PROCESSORS: ON ONE WITH",
     "ENTER ÖFFNET DIE LISTE DER AMD-X3D-PROZESSOREN. BEI V-CACHE AUF EINEM VON ZWEI CCDS LAUFEN HEISSE THREADS DORT. AUS ÄNDERT NICHTS. AB NÄCHSTEM START."),
];

#[rustfmt::skip]
const HELP_OFF: [&str; 2] = [
    "AUS, der Standard: nichts wird verschoben, alles läuft wie bisher. Windows und das Spiel verteilen die Threads selbst, wie ein Büro ohne feste Sitzordnung. Die richtige Wahl bei einem Prozessor mit einem CCD, bei Intel und wenn du nicht weißt, was du hast.",
    "OFF, the default: nothing is moved, everything runs as before. Windows and the game spread the threads themselves, like an office without a seating plan. The right pick for a processor with one CCD, for Intel, and when you do not know what you have."];
#[rustfmt::skip]
const HELP_AUTO: [&str; 2] = [
    "Liest aus Windows, über welchen Kernen der größere L3-Cache liegt (GetLogicalProcessorInformationEx), und nimmt diesen CCD; nichts wird aus dem Namen geraten. Dorthin kommen die Threads des Spiels, die sich selbst an Kerne binden (seine 0-7 werden die ersten Kerne mit Cache), und unsere Threads, auf die jedes Bild wartet. Wie ein Navi, das die Straße selbst nachsieht, statt der Karte zu glauben. Bei nur einem L3 (ein CCD oder Cache auf beiden) wird nichts verschoben. Ob es schneller ist, ist nicht gemessen.",
    "Reads from Windows which cores sit under the larger level-3 cache (GetLogicalProcessorInformationEx) and takes that CCD; nothing is guessed from the name. The game's threads that bind themselves to cores go there (its 0-7 become the first cores with the cache), and so do our threads each frame waits for. Like a satnav that looks at the road itself instead of trusting the map. With one level-3 cache only (one CCD, or cache on both) nothing moves. Whether it is faster is not measured."];
#[rustfmt::skip]
const HELP_MANUAL: [&str; 2] = [
    "Du nennst die logischen Prozessoren selbst, etwa 0-15 oder 0-7,16-23: nur Ziffern, Komma und Minus, Bereiche aufsteigend, keine CPU doppelt, nur Nummern, die dieser PC hat, und weniger als alle. Links/Rechts schlägt jede L3-Gruppe dieses PCs vor, also einen CCD. Wie die Sitzordnung selbst schreiben: nur, wenn AUTOMATISCH falsch liegt. Ob es schneller ist, ist nicht gemessen.",
    "You name the logical processors yourself, such as 0-15 or 0-7,16-23: digits, comma and minus only, ranges going up, no CPU twice, only numbers this PC has, and fewer than all. Left/Right offers each level-3 group of this PC, that is a CCD. Like writing the seating plan yourself: only if AUTOMATIC gets it wrong. Whether it is faster is not measured."];
#[rustfmt::skip]
const HELP_BACK: [&str; 2] = [
    "Zurück zu den Einstellungen. Die Wahl hier ist schon gespeichert und wirkt beim nächsten Start.",
    "Back to the settings. The pick here is saved already and applies at the next start."];

/// The rows: OFF, AUTOMATIC, the models, MANUAL, BACK.
const OFF: usize = 0;
const AUTO: usize = 1;
const FIRST_MODEL: usize = 2;
const MANUAL: usize = FIRST_MODEL + MODELS.len();
const BACK: usize = MANUAL + 1;
const ROWS: usize = BACK + 1;

/// What this PC has, read once when the page opens (empty in a test).
pub(super) struct Pc {
    pub(super) brand: String,
    pub(super) groups: Vec<(Vec<u8>, u32)>,
    pub(super) logical: usize,
}

impl Pc {
    fn read() -> Pc {
        let (groups, logical) = ca::this_pc();
        Pc { brand: ca::brand(), groups, logical }
    }

    fn model(&self) -> Option<&'static Model> {
        ca::model_of_brand(&self.brand)
    }
}

pub(super) struct Page {
    file: Option<PathBuf>,
    pc: Pc,
    /// `VICTORY_X3D` and `VICTORY_X3D_CPUS` as the file holds them (the next start's).
    chosen: String,
    cpus: String,
    /// What this start was given.
    started: String,
    pub(super) at: usize,
    input: Option<String>,
    /// The level-3 group Left/Right offered last.
    offered: usize,
}

impl Page {
    pub(super) fn open(file: Option<PathBuf>) -> Page {
        Page::of(file, Pc::read(), std::env::var(X3D).unwrap_or_default())
    }

    pub(super) fn of(file: Option<PathBuf>, pc: Pc, started: String) -> Page {
        let lines = file.as_deref().map(store::read).unwrap_or_default();
        let (chosen, started) = (canon(&store::value(&lines, X3D).unwrap_or_default()), canon(&started));
        let cpus = store::value(&lines, CPUS).unwrap_or_default();
        let at = match chosen.as_str() {
            "auto" => AUTO,
            "manual" => MANUAL,
            id => MODELS.iter().position(|m| m.id == id).map_or_else(
                || pc.model().and_then(|d| MODELS.iter().position(|m| m == d)).map_or(OFF, |i| FIRST_MODEL + i),
                |i| FIRST_MODEL + i,
            ),
        };
        Page { file, pc, chosen, cpus, started, at, input: None, offered: 0 }
    }

    /// The row of the value chosen.
    fn chosen_row(&self) -> usize {
        match self.chosen.as_str() {
            "" => OFF,
            "auto" => AUTO,
            "manual" => MANUAL,
            id => MODELS.iter().position(|m| m.id == id).map_or(OFF, |i| FIRST_MODEL + i),
        }
    }

    /// Saves `x3d` (and the list, for MANUAL) into the file.
    fn choose(&mut self, x3d: &str, cpus: &str) -> Done {
        let Some(file) = self.file.as_deref() else { return Done::say("NO FOLDER FOR THE SETTINGS FILE") };
        let changes = [(X3D, Some(x3d).filter(|v| !v.is_empty())), (CPUS, Some(cpus).filter(|v| !v.is_empty()))];
        if let Err(e) = store::put(file, &changes) {
            tracing::warn!(error = %e, "X3D option: not saved");
            return Done::say("COULD NOT SAVE THE SETTINGS FILE");
        }
        tracing::info!(x3d, cpus, "X3D option: saved for the next start");
        x3d.clone_into(&mut self.chosen);
        cpus.clone_into(&mut self.cpus);
        Done::say(if x3d.is_empty() { "X3D OFF. APPLIES AT THE NEXT START".to_owned() } else { format!("X3D: {}. APPLIES AT THE NEXT START", shown(Lang::En, x3d, cpus)) })
    }

    /// A typed list, checked as the run will check it, and against this PC.
    fn take_typed(&mut self, typed: &str) -> Done {
        let max = self.pc.logical.max(1);
        match ca::parse_cpus(typed, max) {
            Err(r) => Done::say(r.say(max)),
            Ok(lps) if self.pc.logical > 0 && lps.len() >= self.pc.logical => Done::say("FEWER THAN ALL CPUS, ELSE NOTHING MOVES"),
            Ok(lps) => {
                self.input = None;
                self.choose("manual", &ca::ranges(&lps))
            }
        }
    }

    pub(super) fn key(&mut self, vk: u16) -> Done {
        if let Some(typed) = self.input.as_mut() {
            return match vk {
                VK_ESCAPE => {
                    self.input = None;
                    Done::say("INPUT CANCELLED")
                }
                VK_BACK => {
                    typed.pop();
                    Done::quiet()
                }
                VK_RETURN => {
                    let typed = typed.clone();
                    self.take_typed(&typed)
                }
                _ => match pages::typed(vk) {
                    Some(c) if ca::cpu_char(c) && typed.len() < 40 => {
                        typed.push(c);
                        Done::quiet()
                    }
                    Some(c) if ca::cpu_char(c) => Done::say("TOO LONG"),
                    Some(_) => Done::say(ca::CpuReject::BadChar.say(self.pc.logical)),
                    None => Done::quiet(),
                },
            };
        }
        match vk {
            VK_UP => self.at = (self.at + ROWS - 1) % ROWS,
            VK_DOWN => self.at = (self.at + 1) % ROWS,
            VK_ESCAPE => return Done::back(),
            VK_RETURN => {
                return match self.at {
                    OFF => self.choose("", ""),
                    AUTO => self.choose("auto", ""),
                    MANUAL => {
                        self.input = Some(String::new());
                        Done::say("TYPE CPUS (0-7,16-23), ENTER SETS, ESC CANCELS")
                    }
                    BACK => Done::back(),
                    row => {
                        let id = MODELS[row - FIRST_MODEL].id;
                        self.choose(id, "")
                    }
                };
            }
            VK_LEFT | VK_RIGHT if self.at == MANUAL => {
                // Groups with fewer logical processors than all: each a CCD to offer.
                let offers: Vec<String> =
                    self.pc.groups.iter().filter(|(lps, _)| lps.len() < self.pc.logical).map(|(lps, _)| ca::ranges(lps)).collect();
                if offers.is_empty() {
                    return Done::say("NO L3 GROUPS KNOWN ON THIS PC");
                }
                let n = offers.len();
                self.offered = if vk == VK_RIGHT { (self.offered + 1) % n } else { (self.offered + n - 1) % n };
                let list = offers[self.offered].clone();
                return self.take_typed(&list);
            }
            _ => {}
        }
        Done::quiet()
    }

    fn row(&self, lang: Lang, row: usize) -> String {
        let cursor = if row == self.at { '>' } else { ' ' };
        let mark = if row == self.chosen_row() { "[X]" } else { "[ ]" };
        let label = match row {
            OFF => tr(lang, "OFF (DEFAULT: NOTHING CHANGES)"),
            AUTO => tr(lang, "AUTOMATIC (WINDOWS SAYS WHICH CCD)"),
            MANUAL => match &self.input {
                Some(typed) => tr(lang, &format!("MANUAL: CPUS {typed}_")),
                None if self.cpus.is_empty() => tr(lang, "MANUAL: ENTER TYPES CPUS"),
                None => tr(lang, &format!("MANUAL: CPUS {}", self.cpus)),
            },
            BACK => return format!("{cursor} {}", tr(lang, "BACK TO THE SETTINGS")),
            _ => {
                let m = &MODELS[row - FIRST_MODEL];
                let what = if m.pins() { "2 CCD, PINS" } else if m.both { "BOTH CACHED, NO EFFECT" } else { "1 CCD, NO EFFECT" };
                let this = if self.pc.model() == Some(m) { format!(" {}", tr(lang, "(THIS PC)")) } else { String::new() };
                format!("{:<17} {}{this}", m.name, tr(lang, what))
            }
        };
        pages::cut(&format!("{cursor} {mark} {label}"))
    }

    /// The note of the row picked, in German and English.
    fn help(&self) -> [String; 2] {
        let fixed = |h: [&str; 2]| h.map(str::to_owned);
        match self.at {
            OFF => fixed(HELP_OFF),
            AUTO => fixed(HELP_AUTO),
            MANUAL => fixed(HELP_MANUAL),
            BACK => fixed(HELP_BACK),
            row => model_help(&MODELS[row - FIRST_MODEL]),
        }
    }

    pub(super) fn lines(&self, lang: Lang, note: &str) -> Vec<String> {
        let rows: Vec<String> = (0..ROWS).map(|r| self.row(lang, r)).collect();
        let mut head = vec![if self.pc.brand.is_empty() {
            tr(lang, "PROCESSOR NOT KNOWN")
        } else {
            tr(lang, &format!("THIS PC: {}", pages::drawable(&self.pc.brand.to_ascii_uppercase())))
        }];
        head.push(match self.pc.groups.as_slice() {
            [] => tr(lang, "NO L3 GROUPS KNOWN ON THIS PC"),
            [_] => tr(lang, &format!("ONE L3 OVER ALL {} CPUS: NOTHING TO MOVE", self.pc.logical)),
            groups => {
                let all: Vec<String> = groups.iter().map(|(lps, bytes)| format!("{} {} MB", ca::ranges(lps), bytes >> 20)).collect();
                tr(lang, &format!("L3: {}", all.join(" / ")))
            }
        });
        head.push(tr(lang, &format!("DEFAULT: {}  NOW: {}", tr(lang, "OFF"), shown(lang, &self.chosen, &self.cpus))));
        let started_cpus = std::env::var(CPUS).unwrap_or_default();
        let started = if self.started.is_empty() { tr(lang, "NOT SET") } else { shown(lang, &self.started, &started_cpus) };
        head.push(tr(lang, &format!("THIS START: {started}")));
        head.push(String::new());
        let [de, en] = self.help();
        let area = pages::area(head, super::help::text(lang, [&de, &en]));
        pages::layout(lang, TITLE, KEYS, &rows, self.at, area, note, &tr(lang, IDLE))
    }
}

/// A value of `VICTORY_X3D` as the run takes it (`cpu_affinity::mode_of`): trimmed, in small
/// letters, `0` and `off` as unset. A line typed by hand (`7950X3D`, `AUTO`) moved threads in the
/// run while this page, which compared it as written, marked OFF as chosen.
fn canon(value: &str) -> String {
    let value = value.trim().to_ascii_lowercase();
    if matches!(value.as_str(), "0" | "off") { String::new() } else { value }
}

/// A value of `VICTORY_X3D` as the page says it in `lang` (a model by its name, the same in both).
fn shown(lang: Lang, x3d: &str, cpus: &str) -> String {
    match x3d {
        "" => tr(lang, "OFF"),
        "auto" => tr(lang, "AUTOMATIC"),
        "manual" if cpus.is_empty() => tr(lang, "MANUAL"),
        "manual" => tr(lang, &format!("MANUAL {cpus}")),
        id => ca::model(id).map_or_else(|| pages::drawable(&id.to_ascii_uppercase()), |m| m.name.to_owned()),
    }
}

/// A model's note: what it has, and whether the option does anything on it.
fn model_help(m: &Model) -> [String; 2] {
    let laptop = if m.mobile { [" (Laptop)", " (laptop)"] } else { ["", ""] };
    if m.pins() {
        [
            format!(
                "{}{}: {} Kerne auf 2 CCDs, {} MB L3; nur die {} Kerne eines CCDs haben den V-Cache. Gewählt wird verschoben wie bei AUTOMATISCH, aber nur, wenn Windows über dem größeren L3 genau {} Kerne meldet: so bewirkt eine falsche Wahl nichts statt etwas Falsches, wie ein Schlüssel, der nur in sein eigenes Schloss passt. Ob es schneller ist, ist nicht gemessen.",
                m.name, laptop[0], m.cores, m.l3_mb, m.vcache_cores, m.vcache_cores
            ),
            format!(
                "{}{}: {} cores on 2 CCDs, {} MB of L3; only the {} cores of one CCD have the V-Cache. Picked, it moves as AUTOMATIC does, but only if Windows reports exactly {} cores under the larger L3: so a wrong pick does nothing rather than something wrong, like a key that only fits its own lock. Whether it is faster is not measured.",
                m.name, laptop[1], m.cores, m.l3_mb, m.vcache_cores, m.vcache_cores
            ),
        ]
    } else if m.both {
        [
            format!("{}{}: {} Kerne, V-Cache auf beiden CCDs ({} MB L3). Jeder Kern hat den Cache schon, also gibt es nichts zu verschieben: keine Wirkung, wie ein Haus, in dem jedes Zimmer schon Heizung hat.", m.name, laptop[0], m.cores, m.l3_mb),
            format!("{}{}: {} cores, V-Cache on both CCDs ({} MB of L3). Every core has the cache already, so there is nothing to move: no effect, like a house where every room is heated already.", m.name, laptop[1], m.cores, m.l3_mb),
        ]
    } else {
        [
            format!("{}{}: {} Kerne auf einem CCD, {} MB L3. Alle Kerne haben den V-Cache schon, also gibt es nichts zu verschieben: diese Wahl hat ehrlich keine Wirkung, wie ein Haus mit nur einem Zimmer, in dem es kein besseres gibt. AUS lassen.", m.name, laptop[0], m.cores, m.l3_mb),
            format!("{}{}: {} cores on one CCD, {} MB of L3. Every core has the V-Cache already, so there is nothing to move: honestly, this pick has no effect, like a house with one room, where there is no better one. Leave it OFF.", m.name, laptop[1], m.cores, m.l3_mb),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pc_7950() -> Pc {
        Pc { brand: "AMD Ryzen 9 7950X3D 16-Core Processor".to_owned(), groups: vec![((0..16).collect(), 96 << 20), ((16..32).collect(), 32 << 20)], logical: 32 }
    }

    fn pc_5800() -> Pc {
        Pc { brand: "AMD Ryzen 7 5800X3D 8-Core Processor".to_owned(), groups: vec![((0..16).collect(), 96 << 20)], logical: 16 }
    }

    fn typing(p: &mut Page, text: &str) -> Option<String> {
        let mut last = None;
        for c in text.chars() {
            let vk = match c {
                '0'..='9' => c as u16,
                '-' => windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_OEM_MINUS,
                ',' => windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_OEM_COMMA,
                '.' => windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_OEM_PERIOD,
                _ => unreachable!(),
            };
            last = p.key(vk).note.or(last);
        }
        last
    }

    #[test]
    fn a_pick_is_saved_at_once_and_off_takes_the_lines_out() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victory-settings.txt");
        let mut p = Page::of(Some(file.clone()), pc_7950(), String::new());
        // Nothing saved: the cursor stands on this PC's model, OFF is chosen.
        assert_eq!(p.at, FIRST_MODEL + MODELS.iter().position(|m| m.id == "7950x3d").unwrap());
        assert!(p.row(Lang::En, OFF).starts_with("  [X] OFF"));
        assert!(p.row(Lang::En, p.at).ends_with("2 CCD, PINS (THIS PC)"), "{}", p.row(Lang::En, p.at));
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("X3D: RYZEN 9 7950X3D. APPLIES AT THE NEXT START"));
        assert_eq!(store::value(&store::read(&file), X3D).as_deref(), Some("7950x3d"));
        // MANUAL: typed strictly, then the L3 groups offered.
        p.at = MANUAL;
        p.key(VK_RETURN);
        assert_eq!(typing(&mut p, "0-7."), Some("ONLY DIGITS, COMMA AND MINUS".to_owned()));
        assert_eq!(p.input.as_deref(), Some("0-7"));
        typing(&mut p, ",99");
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("ONLY CPUS 0 TO 31"));
        for _ in 0..3 {
            p.key(VK_BACK);
        }
        typing(&mut p, ",16-17");
        p.key(VK_RETURN);
        assert!(p.input.is_none());
        let lines = store::read(&file);
        assert_eq!((store::value(&lines, X3D).as_deref(), store::value(&lines, CPUS).as_deref()), (Some("manual"), Some("0-7,16-17")));
        p.key(VK_RIGHT);
        assert_eq!(store::value(&store::read(&file), CPUS).as_deref(), Some("16-31"));
        p.key(VK_RIGHT);
        assert_eq!(store::value(&store::read(&file), CPUS).as_deref(), Some("0-15"));
        // Every CPU: refused.
        p.key(VK_RETURN);
        typing(&mut p, "0-31");
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("FEWER THAN ALL CPUS, ELSE NOTHING MOVES"));
        p.key(VK_ESCAPE);
        // OFF takes both lines out; reopened, the page reads the file.
        p.at = OFF;
        p.key(VK_RETURN);
        let lines = store::read(&file);
        assert!(store::value(&lines, X3D).is_none() && store::value(&lines, CPUS).is_none());
        p.at = AUTO;
        p.key(VK_RETURN);
        let q = Page::of(Some(file.clone()), pc_7950(), "auto".to_owned());
        assert_eq!((q.at, q.chosen.as_str()), (AUTO, "auto"));
        assert!(p.key(VK_ESCAPE).back);
    }

    /// A line typed by hand is read as the run reads it: any case, and `0` and `off` are off.
    #[test]
    fn a_value_typed_by_hand_is_shown_as_the_run_takes_it() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victory-settings.txt");
        let model = FIRST_MODEL + MODELS.iter().position(|m| m.id == "7950x3d").unwrap();
        for (typed, row, now, started) in [
            ("7950X3D", model, "RYZEN 9 7950X3D", "RYZEN 9 7950X3D"),
            (" AUTO ", AUTO, "AUTOMATIC", "AUTOMATIC"),
            ("Manual", MANUAL, "MANUAL", "MANUAL"),
            ("off", OFF, "OFF", "NOT SET"),
            ("0", OFF, "OFF", "NOT SET"),
        ] {
            std::fs::write(&file, format!("VICTORY_X3D={typed}\r\n")).unwrap();
            assert_eq!(ca::mode_of(typed, "0-7").is_ok_and(|m| m != ca::Mode::Off), row != OFF, "{typed}");
            let p = Page::of(Some(file.clone()), pc_7950(), typed.to_owned());
            assert_eq!((p.chosen_row(), p.at), (row, if row == OFF { model } else { row }), "{typed}");
            let lines = p.lines(Lang::En, "");
            assert!(lines.contains(&format!("DEFAULT: OFF  NOW: {now}")), "{typed}: {lines:#?}");
            assert!(lines.contains(&format!("THIS START: {started}")), "{typed}: {lines:#?}");
        }
    }

    /// Past the input's forty characters a digit is refused for the length, not as a wrong character.
    #[test]
    fn a_list_longer_than_the_input_is_said_to_be_too_long() {
        let mut p = Page::of(None, pc_7950(), String::new());
        p.at = MANUAL;
        p.key(VK_RETURN);
        assert_eq!(typing(&mut p, &"0,".repeat(21)), Some("TOO LONG".to_owned()));
        assert_eq!(p.input.as_deref().map(str::len), Some(40));
        assert_eq!(tr(Lang::De, "TOO LONG"), "ZU LANG");
    }

    #[test]
    fn on_one_ccd_the_page_says_it_does_nothing() {
        let p = Page::of(None, pc_5800(), String::new());
        let lines = p.lines(Lang::En, "");
        assert!(lines.iter().any(|l| l == "ONE L3 OVER ALL 16 CPUS: NOTHING TO MOVE"), "{lines:#?}");
        assert!(p.row(Lang::En, p.at).contains("RYZEN 7 5800X3D   1 CCD, NO EFFECT (THIS PC)"), "{}", p.row(Lang::En, p.at));
        let [de, en] = p.help();
        assert!(en.contains("no effect") && de.contains("keine Wirkung"));
        // Without a settings file: said, not saved.
        let mut p = p;
        p.at = AUTO;
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("NO FOLDER FOR THE SETTINGS FILE"));
    }

    /// Every row, in both languages, with HELP's note: in the table, drawn, and fitting the area.
    #[test]
    fn every_row_has_both_languages_and_fits() {
        let mut keys: Vec<&str> = super::super::i18n::keys().collect();
        for (en, de) in WORDS.iter().chain(ABOUT) {
            assert!(!keys.contains(en), "twice: {en}");
            keys.push(en);
            assert_eq!(en.matches("{}").count(), de.matches("{}").count(), "{en}");
        }
        let _ = super::super::i18n::missed();
        for pc in [pc_7950(), pc_5800(), Pc { brand: String::new(), groups: Vec::new(), logical: 0 }] {
            let mut p = Page::of(None, pc, "manual".to_owned());
            for lang in [Lang::En, Lang::De] {
                for at in 0..ROWS {
                    p.at = at;
                    for typing in [None, Some("0-7".to_owned())] {
                        p.input = typing;
                        for note in ["", "X3D OFF. APPLIES AT THE NEXT START", "X3D: RYZEN 9 7950X3D. APPLIES AT THE NEXT START", "ONLY CPUS 0 TO 31", "INPUT CANCELLED", "NO FOLDER FOR THE SETTINGS FILE", "COULD NOT SAVE THE SETTINGS FILE"] {
                            let lines = p.lines(lang, note);
                            assert_eq!(lines.len() + 1, super::super::TALL as usize);
                            for l in &lines {
                                assert!(l.chars().count() <= super::super::COLUMNS as usize, "{l}");
                                assert!(l.chars().all(|c| c == ' ' || super::super::letter(c) != super::super::glyph(b'#')), "{l}");
                            }
                        }
                    }
                    // The note and the head fit the area whole.
                    let [de, en] = p.help();
                    let n = 5 + super::super::help::wrap(super::super::help::text(lang, [&de, &en]), super::super::COLUMNS as usize).len();
                    assert!(n <= pages::AREA, "{at}: {n}");
                }
            }
        }
        for r in [ca::CpuReject::Empty, ca::CpuReject::BadChar, ca::CpuReject::EmptyPart, ca::CpuReject::Backwards, ca::CpuReject::TooBig, ca::CpuReject::Twice] {
            let _ = tr(Lang::De, &r.say(32));
        }
        for l in ABOUT_ITEM {
            assert!(l.chars().count() <= super::super::COLUMNS as usize);
        }
        let missed = super::super::i18n::missed();
        assert!(missed.is_empty(), "not in German: {missed:?}");
    }
}
