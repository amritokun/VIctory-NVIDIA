//! HILFE / HELP (F1): with it on, a short note in German and then in English under the line
//! picked, for someone who does not know the words: what the line does, and what it costs or
//! gives. Each language is at most two lines of the box ([`WIDTH`], `every_line_has_help`).
//!
//! The notes say only what the code or a measured run shows; where that is not known they say
//! so ("vermutlich" / "likely", "ungetestet" / "untested"). The three English lines under the
//! list (`about_item` in `menu.rs`) stay as they were, for those who know the terms.
//!
//! German is written with its own letters (`Ä Ö Ü ß`, `font.rs`), not spelled around them.

/// A note's column: the box's 60, less the language's mark in front.
pub(super) const WIDTH: usize = 55;
/// The most lines of a language.
#[cfg(test)]
pub(super) const MOST: usize = 2;

/// `text` broken into lines of at most `width` characters, between words.
pub(super) fn wrap(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + 1 + word.chars().count() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}

/// The box's lines of a note: German, then English, each marked.
pub(super) fn lines([de, en]: [&str; 2]) -> Vec<String> {
    let mut out = Vec::new();
    for (mark, text) in [("  DE ", de), ("  EN ", en)] {
        for (i, line) in wrap(text, WIDTH).into_iter().enumerate() {
            out.push(format!("{}{line}", if i == 0 { mark } else { "     " }));
        }
    }
    out
}

/// The note of a setting of the main page, by its variable.
#[rustfmt::skip]
pub(super) fn item(var: &str) -> Option<[&'static str; 2]> {
    Some(match var {
        "VICTORY_ADVISOR" => [
            "Zeigt oben, was die Bildrate bremst (Grafikkarte, CPU, Shader) und was helfen kann. F2 schaltet es.",
            "Shows at the top what holds the frame rate back (card, CPU, shaders) and what may help. F2 toggles it."],
        super::HELP => [
            "AN: unter der gewählten Zeile steht diese kurze Erklärung auf Deutsch und Englisch. Sofort wirksam.",
            "ON: this short note in German and English under the line picked. Works at once."],
        super::GAME => [
            "Öffnet die Grafik- und Toneinstellungen des Spiels selbst (settings.xml). Wirkt beim nächsten Start.",
            "Opens the game's own picture and sound settings (settings.xml). Applies at the next start."],
        "VICTORY_MENU_DLSS" => [
            "Das Spiel rechnet kleiner, DLSS vergrößert das Bild. QUALITY sieht am besten aus, PERFORMANCE ist schneller.",
            "The game draws a smaller picture and DLSS enlarges it. QUALITY looks best, PERFORMANCE is faster."],
        "VICTORY_MENU_FRAMEGEN" => [
            "Fügt berechnete Zwischenbilder ein: flüssiger, aber etwas mehr Verzögerung. Ab 3X nur RTX 50 (oder Mod).",
            "Adds made-up frames in between: smoother, but a little more input delay. 3X and up: RTX 50 (or a mod)."],
        "VICTORY_MENU_FG_TYPE" => [
            "Welche Zwischenbild-Technik: DLSS ab RTX 40, sonst AMD FSR 3 (nur 2X). AUTO wählt passend zur Karte.",
            "Which frame generation: DLSS on RTX 40 and up, else AMD FSR 3 (2X only). AUTO picks for your card."],
        "VICTORY_MOVIE_GATE" => [
            "AN: Zwischenbilder pausieren in Videos. Das Spiel spielt fast immer ein Video, also oft ganz aus.",
            "ON: frame generation pauses in movies. The game nearly always plays one, so often off all the time."],
        super::MFG => [
            "Fremder Mod für DLSS-Zwischenbilder auf RTX 20 und 30. Von NVIDIA nicht unterstützt; bei Fehlern AUS.",
            "Someone else's mod: DLSS frame generation on RTX 20 and 30. Not supported by NVIDIA; OFF if it fails."],
        super::FORCE_MFG => [
            "Erzwingt 3X-Zwischenbilder auf RTX 40 über einen Mod. Die Bildfolge ist dort ungleichmäßiger als 2X.",
            "Forces 3X frame generation on RTX 40 through a mod. Frames come less evenly there than at 2X."],
        "VICTORY_MENU_FPS" => [
            "Höchste Bildrate. 30 wie auf der Konsole. Eine Grenze gibt gleichmäßigere Bilder und eine kühlere Karte.",
            "Highest frame rate. 30 as on the console. A cap gives more even frames and a cooler card."],
        "VICTORY_FPS_LINE" => [
            "Zeigt oben links die Bildrate und die Zeit je Bild.",
            "Shows the frame rate and time per frame at the top left."],
        "VICTORY_PANEL" => [
            "Eine Tafel mit Messwerten: Bildzeiten, Karte, Speicher. Für Fehlersuche. F3 schaltet sie.",
            "A panel of numbers: frame times, card, memory. For finding faults. F3 toggles it."],
        "VICTORY_FULLSCREEN" => [
            "AN: das Spiel füllt den Bildschirm ohne Rahmen. AUS: ein normales Fenster.",
            "ON: the game fills the screen without a border. OFF: a normal window."],
        "VICTORY_CONTROLS" => [
            "Welche Tastenhinweise das Spiel zeigt und was es als Eingabe sieht: automatisch, Tastatur oder Controller.",
            "Which button prompts the game shows and what input it sees: automatic, keyboard or controller."],
        "VICTORY_MOUSE_CAPTURE" => [
            "AN: die Maus bleibt im Spielfenster und der Zeiger ist versteckt. AUS: der Zeiger bleibt frei.",
            "ON: the mouse stays in the game window, its pointer hidden. OFF: the pointer stays free."],
        "VICTORY_MNK" => [
            "AN: mit Tastatur und Maus spielen (Tasten unter KEY BINDINGS). AUS: nur Controller.",
            "ON: play with keyboard and mouse (keys in KEY BINDINGS). OFF: controllers only."],
        super::BINDS => [
            "Enter öffnet die Liste der Aktionen, um eine andere Taste oder Maustaste darauf zu legen.",
            "Enter opens the list of actions, to put another key or mouse button on one."],
        "VICTORY_VEHICLE_AUTO_CENTER" => [
            "AN: die Kamera schwenkt beim Fahren zurück hinter das Fahrzeug. AUS: sie bleibt, wo du sie hindrehst.",
            "ON: the camera swings back behind the vehicle you drive. OFF: it stays where you turn it."],
        "VICTORY_IME_ENGLISH" => [
            "AN: im Spielfenster gilt ein englisches Tastaturlayout, damit eine andere Eingabesprache nicht stört.",
            "ON: an English keyboard layout in the game window, so another input language does not get in the way."],
        super::ADAPTER => [
            "Welche Grafikkarte das Spiel nutzt, wenn der PC mehrere hat. AUTO lässt Windows und das Spiel wählen.",
            "Which graphics card runs the game on a PC with several. AUTO lets Windows and the game pick."],
        super::CONSOLE => [
            "Welche Konsole das Spiel spielt. Series X: mehr Detail. Series S: weniger, schneller auf kleinen Karten.",
            "Which console the game runs as. Series X: more detail. Series S: less detail, faster on smaller cards."],
        super::X_RES => [
            "In welcher Größe das Spiel als Series X zeichnet. Kleiner ist schneller, größer ist schärfer.",
            "The size the game draws at as a Series X. Smaller is faster, bigger is sharper."],
        super::S_RES => [
            "Zeichengröße als Series S; das Bild ist 1920x1080. Außer 720 braucht es DLSS. Kleiner ist schneller.",
            "Drawing size as a Series S; the picture is 1920x1080. Other than 720 needs DLSS. Smaller is faster."],
        super::RENDER_PATH => [
            "DLSS SR ist der normale Start. Der DLSS5-Feeder ist ein Versuch über ReShade, seine Dateien fehlen hier.",
            "DLSS SR is the usual start. The DLSS5 feeder is a trial through ReShade; its files are not in this build."],
        "VICTORY_FAST_INPUT" => [
            "AN: der Controller wird alle 2 statt 8 ms gelesen. Etwas weniger Verzögerung, etwas mehr CPU-Arbeit.",
            "ON: the controller is read every 2 ms, not 8. A little less delay, a little more CPU work."],
        "VICTORY_ALIAS_TARGETS" => [
            "AN teilt Grafikspeicher wie die Konsole, flackert aber mit DLSS-Zwischenbildern. AUS braucht mehr Speicher.",
            "ON shares card memory as the console does, but flickers with DLSS frame gen. OFF needs more memory."],
        "VICTORY_SWAP_BUFFERS" => [
            "Wie viele Puffer das Bild zum Zeigen hat. 8 ist der Standard; weniger nur für Tests.",
            "How many buffers the picture is shown from. 8 is the default; fewer only for tests."],
        "VICTORY_REFLEX" => [
            "NVIDIA Reflex senkt die Verzögerung der Eingabe. BOOST hält die Karte zusätzlich hoch getaktet.",
            "NVIDIA Reflex lowers input delay. BOOST also keeps the card clocked up."],
        "VICTORY_DLSS_PRESET" => [
            "Welches DLSS-Modell hochskaliert. DEFAULT: das des Spiels. AUTO: was NVIDIA für den Modus rät.",
            "Which DLSS model upscales. DEFAULT: the game's own. AUTO: what NVIDIA advises for the mode."],
        "VICTORY_AMBIENT" => [
            "Ersatzlicht für Stellen, die das Spiel mit Raytracing beleuchtet. Höher ist heller im Schatten.",
            "Stand-in light for places the game lights with ray tracing. Higher is brighter in the shade."],
        "VICTORY_SHADOW_LIFT" => [
            "Hellt sehr dunkle Bildteile grau auf. 0% ist aus. Sofort wirksam.",
            "Lifts very dark parts of the picture towards gray. 0% is off. Works at once."],
        "VICTORY_PROBE_NEUTRAL" => [
            "AN: neutrales graues Licht, wo das Ersatzlicht keins hat, statt eines Farbstichs.",
            "ON: plain gray light where the stand-in light has none, in place of a colour cast."],
        "VICTORY_AMBIENT_SPECULAR" => [
            "AN: Spiegelungen bekommen einen Ersatz statt des Himmels. Bei seltsamen Farben AUS.",
            "ON: reflections get a stand-in in place of the sky. OFF if colours look odd."],
        "VICTORY_AMBIENT_AIR" => [
            "Obergrenze für das Licht in Nebel und Dunst. Kleiner verhindert zu hell leuchtenden Nebel.",
            "A cap on the light in fog and haze. Lower keeps fog from glowing too bright."],
        "VICTORY_BVH_BUILDER" => [
            "Raytracing des Spiels: Licht, Schatten, Spiegelungen. Am schönsten, aber langsamer und braucht mehr Speicher.",
            "The game's ray tracing: light, shadows, reflections. Looks best, is slower, needs more card memory."],
        "VICTORY_WATER_LIGHT" => [
            "AN: Wasser bekommt das Licht seiner Tiefe. AUS: dunkleres, blaueres Wasser.",
            "ON: water gets the light of its depth. OFF: darker, bluer water."],
        "VICTORY_LEAVE_OUT" => [
            "Lässt zwei Schritte weg (Gesichter verschieben, Hitzeflimmern). Schneller; sie störten das Bild.",
            "Leaves out two steps of the game (face relocation, heat haze). Faster; they broke the picture."],
        "VICTORY_EARLY_DEPTH" => [
            "AN: verdeckte Pixel werden früh verworfen, wie auf der Konsole. AUS nur für Tests.",
            "ON: hidden pixels are dropped early, as on the console. OFF only for tests."],
        "VICTORY_WC_NO_BACK" => [
            "AN: große Puffer bleiben auf der Karte statt jedes Bild zurückkopiert zu werden. AUS nur zum Testen.",
            "ON: big buffers stay on the card, not copied back each frame. OFF only for tests."],
        "VICTORY_SOFT_VIEWS" => [
            "AN: doppelt abgebildeter Speicher wird kopiert statt geteilt; das verhinderte Hänger bei Schnitten.",
            "ON: memory mapped twice is copied, not shared; that stopped freezes at cuts."],
        "VICTORY_TEXTURE_NO_WAIT" => [
            "AN: noch ladende Texturen werden gezeigt statt abgewartet. Weniger Ruckler, kurz unscharf.",
            "ON: textures still loading are shown, not waited for. Fewer stalls, blurry for a moment."],
        "VICTORY_PAINTED_EVERY" => [
            "Wie oft neu bemalte Texturen geprüft werden. Öfter zeigt Änderungen früher, kostet Zeit.",
            "How often repainted textures are checked. More often shows changes sooner, costs time."],
        "VICTORY_RELAY" => [
            "Schickt die Zeichenbefehle über einen eigenen Thread. Höhere Stufe schneller; bei kaputten Dreiecken senken.",
            "Sends the drawing over a thread of ours. Higher stages are faster; lower it if triangles break."],
        "VICTORY_CARD_STEPS" => [
            "Arbeitsschritte, die auf die CPU warteten, macht die Karte selbst. Bei Bildfehlern senken.",
            "Steps that waited on the CPU are done on the card. Lower it if the picture breaks."],
        "VICTORY_PLACED_FILLS" => [
            "AN: eine Füllung liest frisch Kopiertes direkt von der Karte statt zu warten. Technisch.",
            "ON: a fill reads what a copy just wrote from the card, not after a wait. Technical."],
        "VICTORY_NARROW_BARRIERS" => [
            "AN: Wartepunkte auf der Karte decken nur das Nötige ab. Ein Test: bei Bildfehlern AUS.",
            "ON: waits on the card cover only what is used. A test: OFF if the picture breaks."],
        "VICTORY_INDIRECT_BATCH" => [
            "Bündelt Zeichenbefehle, die die Karte selbst ausrechnet. Höher bündelt mehr; fehlen Teile: senken.",
            "Batches draws the card works out itself. Higher batches more; lower it if parts go missing."],
        "VICTORY_CARD_BUFFERS_MIN_KB" => [
            "Ab welcher Puffergröße Änderungen auf der Karte gesucht werden. 64: weniger CPU, mehr Kartenspeicher.",
            "Smallest buffer checked for changes on the card. 64: less CPU time, more card memory."],
        "VICTORY_PORT_CONSTANTS" => [
            "AN: ein kleiner Grafikspeicher des Spiels liegt direkt auf der Karte. Ein Test: bei Bildfehlern AUS.",
            "ON: a small graphics heap of the game lives on the card. A test: OFF if the picture breaks."],
        "VICTORY_THIN" => [
            "AN: Zeichenbefehle werden auf eigenen Threads erfasst. Meist schneller; Zwischenbilder brauchen es.",
            "ON: drawing calls are recorded on our threads. Usually faster; frame generation needs it."],
        "VICTORY_JOIN_PARTS" => [
            "Wie viele Arbeitsteile als eins an die Karte gehen. 8: weniger, größere Pakete, weniger CPU-Zeit.",
            "How many parts of work go to the card as one. 8: fewer, bigger pieces, less CPU time."],
        "VICTORY_ASYNC_SUBMIT" => [
            "AN: Arbeit für die Karte geht über einen eigenen Thread. Erlaubt Zwischenbilder ohne THIN LISTS.",
            "ON: work for the card goes through a thread of ours. Lets frame generation run without THIN."],
        _ => return None,
    })
}

/// The note of an action line of the main page, by its place in `ACTIONS`.
#[rustfmt::skip]
pub(super) fn action(i: usize) -> [&'static str; 2] {
    match i {
        0 => ["Speichert und startet das Spiel neu. Fortschritt seit dem letzten Spielstand geht verloren.",
              "Saves and starts the game again. Progress since your last game save is lost."],
        1 => ["Speichert für den nächsten Start. Jede Änderung wird ohnehin sofort gespeichert.",
              "Saves for the next start. Every change is saved at once anyway."],
        super::PRELOAD => ["Baut alle Shader vorab und startet neu. Dauert lange; sie werden dann nicht erst beim Spielen gebaut.",
              "Makes every shader ahead and restarts. Takes long; they are then not made while you play."],
        super::CLEAR => ["Löscht die gebauten Shader und startet neu. Der erste Start danach kann Bildteile vermissen.",
              "Deletes the shaders made and restarts. The first start after may miss parts of the picture."],
        super::RESET => ["Löscht deine gespeicherten Einstellungen: beim nächsten Start gelten die Standards.",
              "Deletes your saved settings: the defaults come back at the next start."],
        super::EXPORT => ["Packt deinen Spielstand als ZIP in den Ordner SAVES neben dem Spiel, zum Weitergeben.",
              "Zips your save into SAVES beside the game, to pass on."],
        super::IMPORT => ["Wählt einen Spielstand-ZIP aus SAVES und startet damit neu. Der alte wird vorher gesichert.",
              "Picks a save zip from SAVES and restarts with it. The old one is zipped first."],
        super::SAVE_PROFILE => ["Merkt sich alle Einstellungen hier als Profil 1.",
              "Keeps every setting here as profile 1."],
        super::LOAD_PROFILE => ["Setzt alle Einstellungen auf Profil 1. Vieles wirkt erst beim nächsten Start.",
              "Sets every setting to profile 1. Much of it applies at the next start."],
        _ => ["Schließt dieses Menü. Änderungen sind schon gespeichert.",
              "Closes this menu. Changes are already saved."],
    }
}
