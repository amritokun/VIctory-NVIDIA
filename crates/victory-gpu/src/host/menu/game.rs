//! GAME SETTINGS (F1): the game's own options from its `settings.xml` (`crate::game_settings`),
//! each a line: a switch changes with Left/Right or Enter; a number has a slider that
//! Left/Right moves by its step, and Enter opens an input for a value typed (digits, a leading
//! minus where the value may be negative, one point in a decimal; a comma is refused, not read
//! as a point). SAVE writes the changed values into the file (the game reads it at its next
//! start); PERSISTENT keeps them and has the launcher write them again at every start
//! (`game_settings::start`), since the game writes the whole file when its own settings are
//! saved. Changes not saved are dropped on leaving (a second Esc or Enter on BACK).

use std::path::PathBuf;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    VK_BACK, VK_DECIMAL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_RETURN, VK_RIGHT,
    VK_SUBTRACT, VK_UP,
};

use super::i18n::{self, Lang, tr};
use crate::game_settings::{self as gs, Doc, Kept, Kind, Spec};

/// The lines after the options.
const SAVE: usize = 0;
const PERSISTENT: usize = 1;
const BACK: usize = 2;
const ACTIONS: [&str; 3] = ["SAVE TO SETTINGS.XML (NEXT START)", "PERSISTENT (EVERY START)", "BACK TO THE SETTINGS"];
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
pub(super) const ABOUT_BACK: [&str; 3] = [
    "BACK TO THE VICTORY SETTINGS. CHANGES NOT SAVED ARE",
    "DROPPED. LEFT OUT HERE: WHAT THE LAUNCHER SETS ITSELF",
    "(OUTPUT AND UI SIZE, FSR MODE).",
];

/// What a key did: the note to show (none: the usual one), and whether the page is left.
pub(super) struct Done {
    pub(super) note: Option<String>,
    pub(super) back: bool,
}

impl Done {
    fn say(note: impl Into<String>) -> Done {
        Done { note: Some(note.into()), back: false }
    }
    fn quiet() -> Done {
        Done { note: None, back: false }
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
    /// BACK was asked with changes not saved: the next one leaves.
    warned: bool,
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
        let data = crate::save_share::data().ok_or("DATA FOLDER NOT KNOWN IN THIS START")?;
        let path = gs::xml_path(&data);
        let text = std::fs::read_to_string(&path).map_err(|_| "NO SETTINGS.XML YET: THE GAME WRITES IT WHEN IT SAVES")?;
        Page::of(path, text, gs::kept_file()).map_err(|e| {
            tracing::warn!(error = %e, "game settings: settings.xml not read");
            "SETTINGS.XML COULD NOT BE READ"
        })
    }

    pub(super) fn of(path: PathBuf, text: String, kept: Option<PathBuf>) -> std::io::Result<Page> {
        let doc = Doc::parse(text)?;
        let specs: Vec<&'static Spec> = gs::SPECS.iter().filter(|s| doc.get(s.key).is_some()).collect();
        let read: Vec<String> = specs.iter().map(|s| doc.get(s.key).unwrap_or_default().to_owned()).collect();
        let persistent = kept.as_deref().is_some_and(|k| Kept::read(k).on);
        Ok(Page { path, doc, specs, values: read.clone(), read, at: 0, input: None, kept, persistent, warned: false })
    }

    fn rows(&self) -> usize {
        self.specs.len() + ACTIONS.len()
    }

    fn action(&self) -> Option<usize> {
        self.at.checked_sub(self.specs.len())
    }

    /// The changed values, by path.
    fn changes(&self) -> Vec<(String, String)> {
        self.specs
            .iter()
            .zip(self.values.iter().zip(&self.read))
            .filter(|(_, (now, was))| now != was)
            .map(|(s, (now, _))| (s.key.to_owned(), now.clone()))
            .collect()
    }

    /// A key pressed while the page is shown.
    pub(super) fn key(&mut self, vk: u16) -> Done {
        if let Some(typed) = self.input.as_mut() {
            let kind = self.specs[self.at].kind;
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
                        self.values[self.at] = value;
                        self.input = None;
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
                    return Done { note: None, back: true };
                }
                return Done::say(LEAVE);
            }
            VK_LEFT | VK_RIGHT | VK_RETURN if self.action() == Some(PERSISTENT) => return self.toggle_persistent(),
            VK_RETURN if self.action() == Some(SAVE) => return self.save(),
            VK_LEFT | VK_RIGHT if self.action().is_none() => {
                let kind = self.specs[self.at].kind;
                self.values[self.at] = gs::stepped(kind, &self.values[self.at], if vk == VK_LEFT { -1 } else { 1 });
            }
            VK_RETURN if self.action().is_none() => {
                let kind = self.specs[self.at].kind;
                if kind == Kind::Bool {
                    self.values[self.at] = gs::stepped(kind, &self.values[self.at], 1);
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
            self.doc.set(k, v);
        }
        if let Err(e) = gs::write_xml(&self.path, self.doc.text()) {
            tracing::warn!(error = %e, path = %self.path.display(), "game settings: not saved");
            return Done::say("COULD NOT WRITE SETTINGS.XML");
        }
        tracing::info!(changed = changes.len(), path = %self.path.display(), "game settings: saved");
        self.read = self.values.clone();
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
        let Some(spec) = self.specs.get(row) else {
            let a = row - self.specs.len();
            return if a == PERSISTENT {
                format!("{cursor} {:<LABEL$}   < {} >", tr(lang, ACTIONS[a]), tr(lang, if self.persistent { "ON" } else { "OFF" }))
            } else {
                format!("{cursor} {}", tr(lang, ACTIONS[a]))
            };
        };
        let value = &self.values[row];
        let mark = if *value != self.read[row] { " *" } else { "" };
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
        let Some(spec) = self.specs.get(self.at) else { return Vec::new() };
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

    /// The bilingual note of the line picked.
    pub(super) fn help(&self) -> [&'static str; 2] {
        match self.action() {
            None => self.specs[self.at].help,
            Some(SAVE) => HELP_SAVE,
            Some(PERSISTENT) => HELP_PERSISTENT,
            Some(_) => HELP_BACK,
        }
    }

    /// The three English lines under the list: the range and how to change it.
    fn about(&self) -> [String; 3] {
        let fixed = |a: [&str; 3]| a.map(str::to_owned);
        match self.action() {
            Some(SAVE) => fixed(ABOUT_SAVE),
            Some(PERSISTENT) => fixed(ABOUT_PERSISTENT),
            Some(_) => fixed(ABOUT_BACK),
            None => {
                let spec = self.specs[self.at];
                match spec.kind {
                    Kind::Bool => [
                        format!("{}: NOW {}", spec.key.rsplit('/').next().unwrap_or(spec.key), self.values[self.at]).to_ascii_uppercase(),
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
            let value = self.specs.get(self.at).map(|spec| {
                let shown = |v: &str| tr(lang, shown(spec.kind, v));
                tr(lang, &format!("DEFAULT: {}  NOW: {}", shown(spec.default), shown(&self.values[self.at]))).chars().take(super::COLUMNS as usize).collect()
            });
            let notes: Vec<String> = self.range_notes().iter().map(|l| tr(lang, l).chars().take(super::COLUMNS as usize).collect()).collect();
            out.extend(super::help::area(lang, value, Some(notes), self.help()));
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

    fn at(p: &Page, key: &str) -> usize {
        p.specs.iter().position(|s| s.key == key).unwrap()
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
        assert_eq!(p.specs[p.at].kind.range(), Some((0.5, 1.4)));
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
        assert_eq!(p.values[grass], "0.900000");
        assert!(p.row(Lang::En, grass).contains("[====------] 0.900000 *"), "{}", p.row(Lang::En, grass));
        p.at = blur;
        p.key(VK_RETURN);
        assert_eq!(p.values[blur], "false");
        // Typing: a comma, a second point and a minus are refused, a value out of range too.
        p.at = mip;
        p.key(VK_RETURN);
        assert_eq!(typing(&mut p, "-1,"), Some("NO COMMA, USE A POINT".to_owned()));
        assert_eq!(typing(&mut p, ".5."), Some("ONLY ONE POINT".to_owned()));
        assert_eq!(p.input.as_deref(), Some("-1.5"));
        assert!(p.row(Lang::En, mip).ends_with("INPUT: -1.5_"), "{}", p.row(Lang::En, mip));
        assert!(p.key(VK_RETURN).note.is_none());
        assert_eq!(p.values[mip], "-1.500000");
        p.at = gamma;
        p.key(VK_RETURN);
        assert_eq!(typing(&mut p, "-"), Some("NO MINUS HERE".to_owned()));
        assert_eq!(typing(&mut p, "1."), Some("WHOLE NUMBER, NO POINT".to_owned()));
        typing(&mut p, "99");
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("ONLY 0 TO 30"));
        assert_eq!(p.values[gamma], "15");
        assert_eq!(p.input.as_deref(), Some("199"));
        for _ in 0..3 {
            p.key(VK_BACK);
        }
        typing(&mut p, "20");
        p.key(VK_RETURN);
        assert_eq!(p.values[gamma], "20");
        // Leaving unsaved asks once.
        p.at = p.specs.len() + BACK;
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some(LEAVE));
        p.at = p.specs.len() + SAVE;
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
        p.at = p.specs.len() + PERSISTENT;
        p.key(VK_RIGHT);
        assert!(Kept::read(&dir.path().join(gs::KEPT)).on);
        assert!(p.row(Lang::En, p.at).ends_with("< ON >"));
        // Saved: leaving does not ask.
        assert!(p.key(VK_ESCAPE).back);
    }
}
