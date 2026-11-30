//! HELP / HILFE (F1): with it on, the description area under the list grows from the three lines
//! of `ABOUT` to [`super::HELP_LINES`] (the box grows downwards, `menu::placed`) and says, in the
//! language picked (`i18n`), for someone who does not know the words: the line's default and its
//! value now, then what it does, with an everyday likeness, what it costs or gives and when to
//! change it. The three lines of `ABOUT` (`about_item` in `menu.rs`, upstream's descriptions) are
//! the ground these notes are written on; with HELP off they are shown as before.
//!
//! The notes say only what the code, its comments or a measured run show; where that is not known
//! they say so ("angenommen" / "assumed", "nicht gemessen" / "not measured"). Each is German, then
//! English; the German is written with its own letters (`Ä Ö Ü ß`, `font.rs`).

use super::i18n::Lang;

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

/// A note in `lang`: German first, then English.
pub(super) fn text(lang: Lang, [de, en]: [&str; 2]) -> &str {
    if lang == Lang::De { de } else { en }
}

/// The description area with HELP on: `value` (the default and the value now), the particular
/// note of the moment if any (`ABOUT_NO_DLSS`), then the note in `lang`; [`super::HELP_LINES`]
/// lines (`every_line_has_help_that_fits`; cut there, never past the box).
pub(super) fn area(lang: Lang, value: Option<String>, particular: Option<Vec<String>>, note: [&str; 2]) -> Vec<String> {
    let mut out: Vec<String> = value.into_iter().collect();
    out.extend(particular.unwrap_or_default().into_iter().filter(|l| !l.is_empty()));
    out.extend(wrap(text(lang, note), super::COLUMNS as usize));
    out.resize(super::HELP_LINES, String::new());
    out
}

/// The note of a setting of the main page, by its variable.
#[rustfmt::skip]
pub(super) fn item(var: &str) -> [&'static str; 2] {
    match var {
        "VICTORY_ADVISOR" => [
            "Zeigt oben eine Zeile, was die Bildrate gerade bremst (Grafikkarte, Prozessor oder Shader, die noch gebaut werden) und was helfen kann. Wie eine Anzeige im Auto, die sagt, ob Motor oder Bremse dich langsam macht. Kostet fast nichts. Einschalten, wenn das Spiel ruckelt und du wissen willst, warum. F2 schaltet sie beim Spielen. Wirkt sofort.",
            "Shows a line at the top that says what holds the frame rate back right now (the graphics card, the CPU, or shaders still being built) and what may help. Like a dashboard light that tells you whether the engine or the brakes slow you down. Costs almost nothing. Turn it on when the game feels slow and you want to know why. F2 switches it while you play. Applies at once."],
        super::LANG => [
            "Die Sprache dieses Menüs und seiner Hilfe: ENGLISH oder DEUTSCH. Wie die Untertitel eines Films umstellen: die Anzeige ändert sich, der Film bleibt gleich. Die Einstellungsdatei behält ihre Namen und Werte in jedem Fall, sonst ändert sich nichts. Wirkt sofort.",
            "The language of this menu and its help: ENGLISH or DEUTSCH. Like switching a film's subtitles: what is shown changes, the film stays the same. The settings file keeps its names and values either way, and nothing else changes. Applies at once."],
        super::HELP => [
            "AN: dieser Bereich unter der Liste erklärt die gewählte Zeile in einfachen Worten, in der gewählten Sprache, mit Standard und jetzigem Wert. Wie ein Audioguide im Museum: einschalten, wenn du mehr wissen willst. Das Fenster wird dafür nach unten größer. AUS: die kurzen Zeilen wie bisher. Wirkt sofort.",
            "ON: this area under the list explains the line picked in plain words, in the language picked, with its default and its value now. Like a museum's audio guide: turn it on when you want to know more. The box grows downwards for it. OFF: the short lines as before. Applies at once."],
        super::x3d::VAR => super::x3d::HELP_ITEM,
        super::vram::VAR => super::vram::HELP_ITEM,
        super::GAME => [
            "Enter öffnet die Bild- und Toneinstellungen des Spiels selbst (settings.xml im Datenordner dieses Starts), auch solche, die das Spielmenü nicht zeigt. Wie die Motorhaube öffnen: mehr Regler, also immer nur einen ändern. SPEICHERN schreibt sie, zuerst mit einer Sicherung; sie wirken beim nächsten Spielstart.",
            "Enter opens the game's own picture and sound options (settings.xml in this start's data folder), also some its own menu does not show. Like opening a car's bonnet: more knobs, so change one at a time. SAVE there writes them, keeping a backup first; they apply at the next start of the game."],
        super::LOGGING => [
            "AUS schaltet das Protokoll ganz ab: keine Logdatei, keine Zeilen im Konsolenfenster, kein Absturzprotokoll (crashes.log), wie ein Fahrtenschreiber, der ausgebaut wird. Spart etwas Arbeit und Platz. Dann kann bei Problemen niemand mehr die Ursache finden. ReShade und seine Add-ons behalten ihre eigenen Logs. Wirkt beim nächsten Start.",
            "OFF turns logging off entirely: no log file, no lines in the console window, no crash log (crashes.log), like taking the flight recorder out. Saves a little work and space. Then nobody can find the cause of a problem. ReShade and its add-ons keep their own logs. Applies at the next start."],
        super::RESHADE_LOG => [
            "Nur beim DLSS5-Feeder. AUS: ReShade schreibt kein ReShade.log (über seinen eigenen Schalter RESHADE_DISABLE_LOGGING); dort stehen auch die Zeilen des RenoDX-Add-ons, wie ein Gästebuch, das zu bleibt. Die Add-ons behalten ihre eigenen Dateien (RenoDX-DLSS5-crash.log, dlss5-feed.log): dafür gibt es keinen Schalter. Ohne Log kann bei Fehlern niemand helfen. Ab nächstem Start.",
            "DLSS5 feeder only. OFF: ReShade writes no ReShade.log (through its own switch, RESHADE_DISABLE_LOGGING); the RenoDX add-on writes its lines there too, like a guest book kept shut. The add-ons keep their own files (RenoDX-DLSS5-crash.log, dlss5-feed.log): there is no switch for those. Without the log nobody can help with an error. Next start."],
        "VICTORY_MENU_DLSS" => [
            "Das Spiel rechnet ein kleineres Bild, NVIDIA DLSS vergrößert es per KI, wie ein guter Fotovergrößerer. QUALITÄT sieht am besten aus, LEISTUNG ist schneller, aber weicher; DLAA glättet nur Kanten in voller Größe. Braucht eine RTX-Karte. AUS: das Bild des Spiels. Wirkt beim nächsten Start.",
            "The game draws a smaller picture and NVIDIA DLSS enlarges it with AI, like a good photo enlarger. QUALITY looks best, PERFORMANCE is faster but softer; DLAA only smooths edges at full size. Needs an RTX card. OFF: the game's own picture. Applies at the next start."],
        "VICTORY_MENU_FRAMEGEN" => [
            "Fügt Zwischenbilder ein, wie ein Daumenkino mit extra eingelegten Zeichnungen: flüssiger, aber Eingaben kommen etwas später an. 2X zeigt doppelt so viele Bilder, ab 3X braucht es RTX 50 (oder einen Mod). Am besten, wenn das Spiel schon flüssig läuft (allgemeiner Rat, hier nicht gemessen).",
            "Adds frames between the game's own, like a flip book with extra drawings slipped in: smoother, but your input arrives a little later. 2X shows twice the frames; 3X and up need an RTX 50 (or a mod). Best when the game already runs smoothly (general advice, not measured here)."],
        "VICTORY_MENU_FG_TYPE" => [
            "Welche Technik die Zwischenbilder macht. DLSS-Zwischenbilder laufen ab RTX 40; AMD FSR 3 auch auf älteren Karten, verdoppelt aber nur (2X). FSR 4 ist ein Versuch. AUTO wählt, was deine Karte kann, wie ein Navi, das nur Straßen nimmt, die dein Auto fahren darf. Nur ändern, wenn eine Technik Fehler zeigt. Wirkt beim nächsten Start.",
            "Which technique makes the frames in between. DLSS frame generation runs on RTX 40 and newer; AMD FSR 3 also runs on older cards but only doubles (2X). FSR 4 is experimental. AUTO picks what your card runs, like a satnav that only takes roads your car may use. Change it only if one of them shows errors. Applies at the next start."],
        "VICTORY_MOVIE_GATE" => [
            "AN pausiert die Zwischenbilder, während das Spiel ein Video abspielt. Das Spiel arbeitet aber auch in der offenen Welt fast jedes Bild an einem Video, daher bleiben sie mit AN oft ganz aus, wie ein Pausenknopf, der fast immer gedrückt ist. AUS lassen, außer Videos zeigen mit Zwischenbildern Fehler. Wirkt beim nächsten Start.",
            "ON pauses frame generation while the game plays a video. But the game works on a video nearly every frame even in the open world, so ON often leaves frame generation off all the time, like a pause button held down nearly always. Leave it OFF unless videos show errors with frame generation. Applies at the next start."],
        super::MFG => [
            "Ein fremder Mod, nicht Teil dieses Projekts: schaltet DLSS-Zwischenbilder auf RTX-20- und -30-Karten frei, wo NVIDIA sie nicht anbietet. Wie ein inoffizieller Reisestecker: kann klappen, garantiert aber niemand. AN lädt ihn beim nächsten Start von seiner GitHub-Seite. NVIDIA unterstützt das nicht; startet das Spiel nicht oder zeigt es Fehler, wieder AUS.",
            "Someone else's mod, not part of this project: it unlocks DLSS frame generation on RTX 20 and 30 cards, where NVIDIA does not offer it. Like an unofficial plug adapter: it may work, but nobody guarantees it. ON downloads it from its GitHub page at the next start. NVIDIA does not support it; if the game fails or shows errors, turn it OFF again."],
        super::FORCE_MFG => [
            "Fordert auf einer RTX-40-Karte 3X-Zwischenbilder über MFG Unlocker (einen Mod) an, obwohl NVIDIA RTX 40 nur 2X gibt. RTX 40 fehlt die Hardware, die die Bilder taktet (Flip Metering), daher kommen sie unruhiger als bei 2X, wie bei einem Jongleur mit einem Ball zu viel. Gibt die Karte weniger, bleibt 2X. Wirkt beim nächsten Start.",
            "On an RTX 40 card, asks for 3X frame generation through MFG Unlocker (a mod), although NVIDIA gives RTX 40 only 2X. RTX 40 lacks the hardware that paces the frames (flip metering), so they come less evenly than at 2X, like a juggler with one ball too many. If the card still gives fewer, 2X stays. Applies at the next start."],
        "VICTORY_MENU_FPS" => [
            "Höchstens so viele Bilder je Sekunde zeigt das Spiel. Wie ein Tempobegrenzer im Auto: nie schneller, dafür ruhiger, und der Motor bleibt kühler. 30 ist die Rate auf der Konsole, KEINE lässt den PC so viele machen, wie er schafft. Eine Grenze knapp unter dem, was dein PC erreicht, gibt gleichmäßigere Bewegung und eine leisere, kühlere Karte. Wirkt beim nächsten Start.",
            "The most frames a second the game may show. Like a speed limiter in a car: never faster, but a steadier ride and a cooler engine. 30 is the console's rate; NONE lets the PC make as many as it can. A cap just below what your PC reaches gives more even motion and a quieter, cooler card. Applies at the next start."],
        "VICTORY_FPS_LINE" => [
            "Eine kleine Zeile oben links mit den Bildern je Sekunde und, mit Zwischenbildern, den gezeigten Bildern. Wie ein Tacho: zeigt nur an, ändert nichts. Kostet fast nichts. Ausschalten für ein sauberes Bild, etwa für Bildschirmfotos oder Videos. Wirkt sofort.",
            "A small line at the top left with the frames a second and, with frame generation, the frames shown. Like a speedometer: it only shows, it changes nothing. Costs almost nothing. Turn it off for a clean picture, for screenshots or videos. Applies at once."],
        "VICTORY_PANEL" => [
            "Eine Tafel mit Messwerten: Bildzeiten, Nutzung von Grafikkarte und Speicher, was übersprungen oder abgewartet wurde. Wie die Messgeräte, die ein Mechaniker anschließt: hilft bei der Fehlersuche, zum Spielen unnötig, und verdeckt einen Teil des Bildes. Einschalten, wenn etwas schlecht läuft und du es melden willst. F3 schaltet sie beim Spielen. Wirkt sofort.",
            "A panel of measurements: frame times, graphics card and memory use, what was skipped or waited for. Like the gauges a mechanic plugs in: useful to find a fault, not needed to play, and it covers part of the picture. Turn it on when something runs badly and you want to report it. F3 switches it while you play. Applies at once."],
        "VICTORY_FULLSCREEN" => [
            "AN: das Spiel füllt den ganzen Bildschirm in einem Fenster ohne Rand, wie ein Bild ohne Bilderrahmen; der Wechsel zu anderen Programmen bleibt schnell. AUS: ein normales Fenster zum Verschieben und Größerziehen, praktisch neben anderen Fenstern. Wirkt beim nächsten Start.",
            "ON: the game fills the whole screen in a window without a border, like a picture without a frame; switching to other programs stays quick. OFF: a normal window you can move and resize, handy next to other windows. Applies at the next start."],
        "VICTORY_CONTROLS" => [
            "Welche Tastenbilder das Spiel zeigt und was es als Eingabe nimmt. AUTO: Controller-Hinweise, Tastatur-Hinweise bei MAUS UND TASTATUR AN. GAMEPAD und DUALSENSE: nur Controller, DUALSENSE liest einen PlayStation-Controller direkt. TASTATUR: das Spiel sieht immer Tastatur und Maus. Wie die Sprache der Wegweiser wählen. Wirkt beim nächsten Start.",
            "Which button pictures the game shows and what it takes as input. AUTO: controller prompts, keyboard prompts with MOUSE AND KEYBOARD on. GAMEPAD and DUALSENSE: controllers only, DUALSENSE reads a PlayStation controller directly. KEYBOARD: the game always sees keyboard and mouse. Like choosing the language of the road signs. Applies at the next start."],
        "VICTORY_MOUSE_CAPTURE" => [
            "AN: die Maus bleibt im Spielfenster, ihr Zeiger ist beim Spielen versteckt, wie an einer Leine, damit sie nicht auf den anderen Bildschirm wandert. Nötig, um mit der Maus frei zu drehen. AUS: der Zeiger bleibt frei, praktisch mit zwei Bildschirmen oder einem Controller. Wirkt beim nächsten Start.",
            "ON: the mouse stays inside the game window and its pointer is hidden while you play, like a leash that keeps it from wandering to the other screen. Needed to turn freely with the mouse. OFF: the pointer stays free, handy with two screens or a controller. Applies at the next start."],
        "VICTORY_MNK" => [
            "AN: mit Tastatur und Maus spielen; die Tasten stehen unter TASTENBELEGUNG (bindings.ini), das Spiel zeigt Tastatur-Hinweise. Wie ein Dolmetscher zwischen deiner Tastatur und einem Spiel, das für Controller gemacht ist. AUS: nur Controller, mit Controller-Hinweisen. Wirkt beim nächsten Start.",
            "ON: play with keyboard and mouse; the keys are in KEY BINDINGS (bindings.ini), and the game shows keyboard prompts. Like an interpreter between your keyboard and a game made for a controller. OFF: controllers only, with controller prompts. Applies at the next start."],
        super::BINDS => [
            "Enter öffnet die Liste der Aktionen und ihrer Tasten. Zeile wählen, Enter, dann die gewünschte Taste oder Maustaste drücken, wie die Knöpfe einer Fernbedienung neu beschriften. Links/Rechts bei MAUSEMPFINDLICHKEIT ändert, wie schnell die Kamera dreht. Gespeichert in bindings.ini, wirkt sofort. Braucht MAUS UND TASTATUR an (danach einmal neu starten).",
            "Enter opens the list of actions and their keys. Pick a line, press Enter, then the key or mouse button you want, like relabelling the buttons of a remote. Left/Right on MOUSE SENSITIVITY changes how fast the camera turns. Saved to bindings.ini, used at once. Needs MOUSE AND KEYBOARD on (and one restart after turning it on)."],
        "VICTORY_VEHICLE_AUTO_CENTER" => [
            "AN: beim Fahren schwenkt das Spiel die Kamera von selbst zurück hinter das Fahrzeug, wie ein Spiegel, der in seine Stellung zurückfedert. AUS: die Kamera bleibt, wo du sie hingedreht hast, für alle, die den Blick selbst lenken. Wirkt sofort.",
            "ON: while you drive, the game swings the camera back behind the vehicle by itself, like a mirror that springs back into place. OFF: the camera stays where you turned it, for those who steer the view themselves. Applies at once."],
        "VICTORY_IME_ENGLISH" => [
            "AN: im Spielfenster gilt ein englisches Tastaturlayout, damit eine andere Eingabesprache (etwa chinesische oder japanische Eingabe) die Tasten nicht vorher abfängt. Wie den passenden Reisestecker aufstecken, bevor man einsteckt. Einschalten, wenn Tasten nichts tun oder ein Eingabefeld öffnen. Wirkt beim nächsten Start.",
            "ON: an English keyboard layout is used in the game window, so another input language (Chinese or Japanese input, say) does not catch the keys first. Like fitting the right plug adapter before plugging in. Turn it on if keys do nothing or open an input box. Applies at the next start."],
        super::ADAPTER => [
            "Welche Grafikkarte das Spiel nutzt, wenn der PC mehrere hat (hier stehen nur Karten mit mindestens 2 GB eigenem Speicher). AUTO: die Karte am Monitor, sonst die mit dem meisten Speicher. Wie wählen, welche Lok den Zug zieht. Ändern etwa auf einem Laptop, der den schwachen eingebauten Chip nimmt. Wirkt beim nächsten Start.",
            "Which graphics card runs the game on a PC with more than one (only cards with 2 GB of their own memory or more are listed). AUTO: the card the monitor is plugged into, else the one with the most memory. Like choosing which engine pulls the train. Change it on a laptop that picks the weak built-in chip, say. Applies at the next start."],
        super::CONSOLE => [
            "Als welche Konsole das Spiel läuft. SERIES X: mehr Detail und ein größeres Bild, für starke Karten. SERIES S: weniger Detail und ein kleineres Bild, schneller auf kleineren Karten. Wie die große und die Taschenbuch-Ausgabe desselben Buchs. Wirkt beim nächsten Start.",
            "Which console the game runs as. SERIES X: more detail and a bigger picture, for strong cards. SERIES S: less detail and a smaller picture, faster on smaller cards. Like the hardback and the paperback of the same book. Applies at the next start."],
        super::X_RES => [
            "In welcher Größe das Spiel als Series X zeichnet. 2560X1440 ist üblich; 1080P AUF 1440P zeichnet in 1920x1080 und vergrößert auf 1440p (schneller, weicher); 3840X2160 ist die eigene 4K-Ausgabe der Konsole (am schärfsten, am langsamsten). Wie ein Foto klein oder groß drucken: größer braucht mehr Tinte und Zeit. Wirkt beim nächsten Start.",
            "The size the game draws at as a Series X. 2560X1440 is the usual; 1080P TO 1440P draws at 1920x1080 and enlarges to 1440p (faster, softer); 3840X2160 is the console's own 4K output (sharpest, slowest). Like printing a photo small or large: larger takes more ink and time. Applies at the next start."],
        super::S_RES => [
            "In welcher Größe das Spiel als Series S rechnet; gezeigt wird 1920x1080. Alles außer 720 braucht DLSS, das mitgestellt wird: 720 QUALITÄT, 626 AUSGEWOGEN, 540 LEISTUNG, 360 ULTRA-LEISTUNG. Kleiner ist schneller und weicher, wie eine kleine Skizze, die vergrößert wird. Kein DLAA: damit stoppt das Spiel. Wirkt beim nächsten Start.",
            "The size the game draws at as a Series S; 1920x1080 is shown. All but 720 need DLSS, which is set with it: 720 quality, 626 balanced, 540 performance, 360 ultra performance. Smaller is faster and softer, like a small sketch blown up. No DLAA: it stops the game. Applies at the next start."],
        super::RENDER_PATH => [
            "Wie play-foxhound.ps1 das Spiel startet. DLSS SR ist der normale Start. DLSS5-FEEDER ist ein Versuchsstart über einen ReShade-Host, dessen Dateien nicht zu diesem Build gehören (Get-DLSS5-Feeder.cmd richtet sie ein); sein neuronaler Teil ist nicht geprüft. Wie eine Teststrecke statt der Autobahn: spannend, kommt aber vielleicht nicht an. Wirkt beim nächsten Start.",
            "How play-foxhound.ps1 starts the game. DLSS SR is the usual start. DLSS5 FEEDER is an experimental start through a ReShade host whose files are not part of this build (Get-DLSS5-Feeder.cmd sets them up); its neural part is not verified. Like a test track instead of the motorway: interesting, but it may not arrive. Applies at the next start."],
        "VICTORY_FAST_INPUT" => [
            "AN: der Controller wird alle 2 statt alle 8 ms gelesen, wie den Briefkasten viermal so oft leeren: Eingaben kommen etwas früher an, für etwas mehr Prozessorzeit. AN lassen, außer der Prozessor ist der Engpass. Wirkt beim nächsten Start.",
            "ON: the controller is read every 2 ms instead of every 8, like emptying the letterbox four times as often: your presses arrive a little sooner, for a little more CPU time. Leave it ON unless the CPU is what holds the game back. Applies at the next start."],
        "VICTORY_ALIAS_TARGETS" => [
            "AN: die Renderziele des Spiels teilen sich Grafikspeicher wie auf der Konsole, wie Mitbewohner in einem Zimmer. Spart Speicher, aber mit DLSS-Zwischenbildern flackerte das Bild und zeigte Blöcke (Upstream 1917, 2247). AUS, der Standard, gibt jedem sein Zimmer und braucht mehr Speicher. Nur AN, wenn ohne Zwischenbilder der Speicher knapp wird. Wirkt beim nächsten Start.",
            "ON: the game's render targets share graphics memory as on the console, like flatmates sharing a room. Saves memory, but with DLSS frame generation the picture flickered and showed blocks (upstream 1917, 2247). OFF, the default, gives each its own room and needs more memory. ON only if memory runs short without frame generation. Applies at the next start."],
        "VICTORY_SWAP_BUFFERS" => [
            "Aus wie vielen Puffern das fertige Bild gezeigt wird; die DLSS-Zwischenbilder erfahren dieselbe Zahl. Wie Teller in einer Restaurantküche: sind genug bereit, wartet niemand aufs Spülen. 8 ist seit Upstream 1233 der Standard; weniger nur für Tests, ruckelt vermutlich eher (angenommen). Wirkt beim nächsten Start.",
            "How many buffers the finished picture is shown from; DLSS frame generation is told the same number. Like plates in a restaurant kitchen: with enough ready, nobody waits for the washing up. 8 is the default since upstream 1233; fewer only for tests, likely to stutter more (assumed). Applies at the next start."],
        "VICTORY_REFLEX" => [
            "NVIDIA Reflex: das Spiel beginnt ein Bild erst, wenn die Grafikkarte fast bereit ist, so stauen sich keine Bilder und Eingaben wirken früher. Wie ein Schalter, der dich erst aufruft, wenn er frei ist. BOOST hält zusätzlich den Takt der Karte hoch (mehr Strom). DLSS-Zwischenbilder brauchen Reflex und lassen es an. Wirkt beim nächsten Start.",
            "NVIDIA Reflex: the game starts a frame only when the graphics card is nearly ready, so no frames queue up and your input shows sooner. Like a counter that only calls you when it is free. BOOST also keeps the card's clock up (more power). DLSS frame generation needs Reflex and keeps it on. Applies at the next start."],
        "VICTORY_DLSS_PRESET" => [
            "Welches DLSS-Modell das Bild vergrößert. STANDARD: das des Spiels. AUTO: was NVIDIA für den genutzten Modus rät (M für LEISTUNG, L für ULTRA-LEISTUNG, K sonst). K, J, M, L wählen eines selbst, wie ein Objektiv für die Kamera. Ändern, wenn das Bild verschmiert oder flimmert. Wirkt beim nächsten Start.",
            "Which DLSS model enlarges the picture. DEFAULT: the game's own. AUTO: what NVIDIA advises for the mode used (M for performance, L for ultra performance, K for the rest). K, J, M, L pick one yourself, like choosing a lens for a camera. Change it if the picture smears or flickers. Applies at the next start."],
        "VICTORY_AMBIENT" => [
            "Licht für Stellen, die das Spiel mit Raytracing beleuchtet, hier ohne Raytracing geschätzt. Wie ein Aufhelllicht, das ein Fotograf in den Schatten stellt. Höhere Werte machen Schatten heller, 0.5 dunkler. AUS: keines, Räume und Schatten werden viel dunkler. Mit RAYTRACING an vermutlich ohne Wirkung (angenommen). Wirkt beim nächsten Start.",
            "Light for places the game lights with its ray tracing, estimated here without it. Like a fill light a photographer puts in the shade. Higher values make shade brighter, 0.5 darker. OFF: none, so rooms and shadows get much darker. Likely no effect with RAY TRACING on (assumed). Applies at the next start."],
        "VICTORY_SHADOW_LIFT" => [
            "Hellt sehr dunkle Teile der Szene grau auf, bevor Menüs und Text gezeichnet werden, wie die Helligkeit eines alten Fernsehers nur im Dunkeln hochdrehen. 0% ist aus, 100% die stärkste Aufhellung; zu viel wirkt ausgewaschen. Nutzen, wenn Nachtszenen zu dunkel sind. Wirkt sofort und wird gespeichert.",
            "Lifts very dark parts of the scene towards gray before menus and text are drawn, like turning up an old TV's brightness only in the dark parts. 0% is off, 100% the strongest lift; too much looks washed out. Use it when night scenes are too dark to see. Applies at once and is saved."],
        "VICTORY_PROBE_NEUTRAL" => [
            "AN: neutrales graues Licht, wo das Ersatzlicht keines hat, statt eines Farbstichs, wie eine weiße Glühbirne statt einer getönten. Ohne Wirkung mit RAYTRACING an oder ERSATZLICHT aus. Einschalten, wenn schattige Stellen seltsam gefärbt aussehen. Wirkt beim nächsten Start.",
            "ON: plain gray light where the light estimate has none, instead of a coloured cast, like a white bulb instead of a tinted one. No effect with RAY TRACING on or LIGHT ESTIMATE off. Turn it on if shaded places look oddly coloured. Applies at the next start."],
        "VICTORY_AMBIENT_SPECULAR" => [
            "AN: Spiegelungen bekommen statt des Himmels einen Ersatz für das, was sie zeigen würden, wie ein Spiegel, der den Raum unscharf errät. Wirkt meist natürlicher, kann aber seltsame Farben annehmen: dann AUS. Wirkt beim nächsten Start.",
            "ON: reflections get a stand-in for what they would show instead of the sky, like a mirror that makes a blurred guess of the room. Looks more natural in most places, but can take odd colours: then turn it OFF. Applies at the next start."],
        "VICTORY_AMBIENT_AIR" => [
            "Eine Obergrenze für das Licht in Nebel und Dunst, wie ein Dimmer an einer Lampe: niedrigere Werte verhindern zu hell leuchtenden Nebel, KEINE lässt ihn, wie das Spiel ihn macht. Ändern, wenn Nebel wie eine leuchtend weiße Wand aussieht. Wirkt beim nächsten Start.",
            "A cap on the light in fog and haze, like a dimmer on a lamp: lower values keep fog from glowing too brightly, NONE leaves it as the game makes it. Change it if fog looks like a glowing white wall. Applies at the next start."],
        "VICTORY_BVH_BUILDER" => [
            "Das Raytracing des Spiels: Licht, Schatten und Spiegelungen wie echtes Licht berechnet, wie der Unterschied zwischen gemalter Kulisse und echtem Raum. Sieht am besten aus, ist aber langsamer und braucht mehr Grafikspeicher. AUS: das ERSATZLICHT springt ein. Mit einer starken Karte einschalten. Wirkt beim nächsten Start.",
            "The game's own ray tracing: light, shadows and reflections worked out like real light, like the difference between a painted backdrop and a real room. Looks best, but is slower and needs more graphics memory. OFF: LIGHT ESTIMATE stands in. Turn it on with a strong card. Applies at the next start."],
        "VICTORY_WATER_LIGHT" => [
            "AN: Wasser bekommt das Licht seiner eigenen Tiefe, tiefes Wasser wirkt tief, wie Sonnenlicht, das in einem See schwindet. AUS: dunkleres, blaueres Wasser, etwas schneller. Ein älteres gespeichertes AUS (ein leerer Wert) zählt ebenfalls als AN. Wirkt beim nächsten Start.",
            "ON: water gets the light of its own depth, so deep water looks deep, like sunlight fading in a lake. OFF: darker, bluer water, a little faster. An older saved OFF (an empty value) also counts as ON. Applies at the next start."],
        "VICTORY_LEAVE_OUT" => [
            "WEGGELASSEN, der Standard: zwei Schritte des Spiels entfallen, das Verschieben der Gesichter und das Hitzeflimmern. Schneller, und auf manchen Karten störten sie das Bild, wie zwei Szenen weglassen, die den Projektor klemmen lassen. AN: das Spiel macht beides, langsamer, das Bild kann schlieren. Wirkt beim nächsten Start.",
            "LEFT OUT, the default: two steps of the game are skipped, the face relocation and the heat haze. Faster, and on some cards they broke the picture, like cutting two scenes that jam the projector. RUN: the game does both, slower, and the picture may smear. Applies at the next start."],
        "VICTORY_EARLY_DEPTH" => [
            "AN: Pixel, die hinter anderen versteckt sind, werden verworfen, bevor sie gefärbt werden, wie auf der Konsole, so wie man die Rückseite einer Wand nicht streicht, die keiner sieht. Schneller. AUS nur für Tests. Wirkt beim nächsten Start.",
            "ON: pixels hidden behind others are thrown away before they are coloured, as on the console, like not painting the back of a wall nobody sees. Faster. OFF only for tests. Applies at the next start."],
        "VICTORY_WC_NO_BACK" => [
            "AN: was Shader in große Puffer schreiben, bleibt auf der Grafikkarte, statt jedes Bild zum PC zurückkopiert zu werden (rund 5 ms je Bild gespart), wie Werkzeug in der Werkstatt lassen, statt es jeden Abend heimzutragen. AUS nur, um ein fehlendes Bildteil zu testen. Wirkt beim nächsten Start.",
            "ON: what shaders write into big buffers stays on the graphics card instead of being copied back to the PC every frame (about 5 ms a frame saved), like leaving the tools at the workshop instead of carrying them home each night. OFF only to test a missing part of the picture. Applies at the next start."],
        "VICTORY_SOFT_VIEWS" => [
            "AN: Speicher, den das Spiel doppelt abbildet, wird als Kopie geführt statt als Windows-Ansicht, die das Spiel bei Szenenschnitten einfrieren ließ. Wie zwei gedruckte Exemplare statt eines Blattes, das hin und her gereicht werden muss. AN lassen. Wirkt beim nächsten Start.",
            "ON: memory the game maps twice is kept as copies, not as Windows views, which froze the game at scene cuts. Like keeping two printed copies instead of one sheet passed back and forth. Leave it ON. Applies at the next start."],
        "VICTORY_TEXTURE_NO_WAIT" => [
            "AN: eine Textur, die noch lädt, wird mit dem gezeigt, was schon da ist, statt auf alles zu warten, wie ein Foto, das erst unscharf und kurz darauf scharf erscheint. Weniger Hänger, kurz eine unscharfe Fläche. AUS wartet und kann ruckeln. Wirkt beim nächsten Start.",
            "ON: a texture still loading is shown with what is there instead of waiting for all of it, like a photo that appears blurry first and sharp a moment later. Fewer stalls, a blurry surface for a moment. OFF waits and may stutter. Applies at the next start."],
        "VICTORY_PAINTED_EVERY" => [
            "Wie oft Texturen, die das Spiel ohne Ankündigung neu bemalt, auf Änderungen geprüft werden. Wie auf ein Whiteboard nach neuen Notizen schauen: öfter zeigt Änderungen früher, kostet aber jedes Bild Zeit. AUS: nur die üblichen Prüfungen. Ändern, wenn sich manche Flächen nicht aktualisieren. Wirkt beim nächsten Start.",
            "How often textures the game paints again without saying so are checked for changes. Like checking a whiteboard for new notes: more often shows changes sooner but takes time every frame. OFF: the usual checks only. Change it if some surfaces do not update. Applies at the next start."],
        "VICTORY_RELAY" => [
            "Schickt die Zeichenbefehle des Spiels über einen eigenen Thread an die Grafikkarte, wie ein Bote, der die Briefe wegbringt, damit du weiterschreiben kannst. Höhere Stufen sind schneller. Manche PCs zeigten kaputte Dreiecke: dann senken, 0 ist aus. Wirkt beim nächsten Start.",
            "Sends the game's drawing to the graphics card from a thread of our own, like a courier who takes your letters so you can keep writing. Higher stages are faster. Some PCs showed broken triangles: then lower it, 0 is off. Applies at the next start."],
        "VICTORY_CARD_STEPS" => [
            "Schritte, bei denen der Prozessor auf die Grafikkarte wartete, erledigt die Karte selbst der Reihe nach, wie ein Koch, der nicht mehr am Ofen wartet, sondern einen Wecker stellt. Höhere Stufen sind schneller; bei Bildfehlern senken. Wirkt beim nächsten Start.",
            "Steps that made the CPU wait for the graphics card are done by the card itself, in order, like a cook who no longer waits at the oven but sets a timer. Higher stages are faster; lower it if the picture breaks. Applies at the next start."],
        "VICTORY_PLACED_FILLS" => [
            "AN: eine Füllung, die frisch Kopiertes liest, nimmt es direkt von der Karte statt nach einer Wartezeit, wie eine Notiz gleich lesen statt nach der Post. Auf manchen PCs schneller. Ein Test: bei Bildfehlern AUS. Wirkt beim nächsten Start.",
            "ON: a fill that reads what a copy just wrote takes it straight from the card instead of after a wait, like reading a note at once instead of after the post. Faster on some PCs. A test: OFF if the picture breaks. Applies at the next start."],
        "VICTORY_NARROW_BARRIERS" => [
            "AN: die Wartepunkte zwischen Arbeiten der Grafikkarte decken nur das Genutzte ab, nicht alles, wie nur die Spur mit Baustelle sperren statt der ganzen Straße. Kann schneller sein. Ein Test: bei Bildfehlern AUS. Wirkt beim nächsten Start.",
            "ON: the waits between pieces of graphics work cover only what is used, not everything, like closing only the lane with roadworks instead of the whole road. Can be faster. A test: OFF if the picture breaks. Applies at the next start."],
        "VICTORY_INDIRECT_BATCH" => [
            "Zeichenbefehle, deren Anzahl die Grafikkarte selbst ausrechnet, gehen gebündelt raus, wie Briefe in einem Stapel statt einzeln zur Post. Höhere Stufen bündeln mehr und sind schneller; fehlen Teile des Bildes, senken. Wirkt beim nächsten Start.",
            "Draws whose count the graphics card works out itself are sent in batches, like posting letters in one bundle rather than one by one. Higher stages batch more and are faster; lower it if parts of the picture go missing. Applies at the next start."],
        "VICTORY_CARD_BUFFERS_MIN_KB" => [
            "Ab welcher Größe Puffer des Spiels auf der Grafikkarte statt vom Prozessor auf Änderungen geprüft werden. 64 KB prüft dort mehr: weniger Prozessorzeit, mehr Grafikspeicher, wie ein Lager, das auch kleine Pakete selbst zählt. 1024 lässt mehr dem Prozessor. Wirkt beim nächsten Start.",
            "The smallest game buffer whose changes are checked on the graphics card instead of by the CPU. 64 KB checks more of them there: less CPU time, more graphics memory, like a warehouse that counts the small parcels too. 1024 leaves more to the CPU. Applies at the next start."],
        "VICTORY_RR" => [
            "AN: DLSS Ray Reconstruction ersetzt DLSS SR und entrauscht Licht und Spiegelungen, weil es Farbe, Richtung und Rauheit jeder Fläche kennt, wie ein Restaurator mit der Vorlage statt nur dem verblassten Foto. Die Angaben kommen aus dem G-Buffer des Spiels, den erst ein Messlauf benennt (VICTORY_RR_PROBE, dann VICTORY_RR_GBUFFER). Fehlt eine, rechnet DLSS SR wie bisher; das Protokoll nennt sie. Braucht DLSS an und NVIDIAs sl.dlss_d.dll und nvngx_dlssd.dll. Im Spiel nicht gemessen. Wirkt nach Neustart.",
            "ON: DLSS Ray Reconstruction takes over from DLSS SR and denoises light and reflections because it knows each surface's colour, direction and roughness, like a restorer with the original, not just the faded photo. These come from the game's G-buffer, which a measuring run names first (VICTORY_RR_PROBE, then VICTORY_RR_GBUFFER). If one is missing, DLSS SR works as before; the log names it. Needs DLSS on and NVIDIA's sl.dlss_d.dll and nvngx_dlssd.dll. Not measured in the game. Applies after a restart."],
        "VICTORY_GPU_DIRTY" => [
            "AN: die Grafikkarte sucht selbst, was ihre Shader in Kopien im PC-Speicher geändert haben, und der Prozessor vergleicht beim Zurückholen nur noch diese Stellen, wie ein Lehrer, dem die Schüler sagen, welche Seiten neu sind, statt das ganze Heft durchzusehen. Hilft nur bei solchen Kopien mit Schreibzugriffen von Shadern; auf Karten mit viel Grafikspeicher vermutlich wenig. Im Spiel nicht gemessen: die Zeile je Bild im Protokoll zeigt, ob es sich lohnt. Wirkt nach Neustart.",
            "ON: the graphics card itself finds what its shaders changed in copies in the PC's memory, and the CPU compares only those parts when it takes them back, like a teacher told which pages are new instead of reading the whole exercise book. Helps only with such copies that shaders write to; likely little on cards with much graphics memory. Not measured in the game: its line per frame in the log shows whether it pays. Applies after a restart."],
        "VICTORY_PORT_CONSTANTS" => [
            "AN: der kleine Grafikspeicher des Spiels liegt direkt im Speicher der Karte statt als Kopien, wie mit dem Original arbeiten statt mit Fotokopien. Ein Test: bei Bildfehlern AUS. Wirkt beim nächsten Start.",
            "ON: the game's small graphics heap lives directly in the card's memory instead of as copies, like working from the original instead of photocopies. A test: OFF if the picture breaks. Applies at the next start."],
        "VICTORY_THIN" => [
            "AN: die Zeichenbefehle des Spiels werden auf eigenen Threads aufgezeichnet, wie mehreren Schreibkräften zugleich diktieren. Meist schneller. Zwischenbilder brauchen es oder ASYNC SENDEN. Gesichter ohne Haut auf manchen PCs kamen von noch nicht gebauten Pipelines, mit AN wie mit AUS. Wirkt beim nächsten Start.",
            "ON: the game's drawing calls are recorded on threads of our own, like dictating to several typists at once. Usually faster. Frame generation needs it, or ASYNC SUBMIT. Faces without skin on some PCs came from pipelines not yet made, with it on or off. Applies at the next start."],
        "VICTORY_JOIN_PARTS" => [
            "Wie viele Arbeitsteile des Spiels als eines an die Grafikkarte gehen. 8 schickt weniger, größere Pakete: weniger Prozessorzeit, wie ein großer Wocheneinkauf statt acht kleiner. 1 schickt jedes Teil einzeln. Wirkt beim nächsten Start.",
            "How many parts of the game's work go to the graphics card as one. 8 sends fewer, bigger pieces: less CPU time, like one big weekly shop instead of eight small ones. 1 sends each part on its own. Applies at the next start."],
        "VICTORY_ASYNC_SUBMIT" => [
            "AN: Arbeit für die Grafikkarte geht der Reihe nach über einen eigenen Thread, wie Briefe am Postschalter abgeben, statt jeden selbst zum Kasten zu tragen. Erlaubt Zwischenbilder mit SCHLANKE LISTEN aus. Wirkt beim nächsten Start.",
            "ON: work for the graphics card is sent, in order, from a thread of our own, like handing letters in at the post office counter instead of walking each to the box. Lets frame generation run with THIN LISTS off. Applies at the next start."],
        _ => ["", ""],
    }
}

/// The note of an action line of the main page, by its place in `ACTIONS`.
#[rustfmt::skip]
pub(super) fn action(i: usize) -> [&'static str; 2] {
    match i {
        super::SAVE_RESTART => ["Speichert diese Einstellungen und startet das Spiel damit neu, wie ein Buch zuklappen und an derselben Stelle wieder aufschlagen. Fortschritt seit dem letzten Spielstand geht verloren, also vorher im Spiel speichern. Nutzen nach einer Änderung, die erst beim nächsten Start wirkt.",
              "Saves these settings and starts the game again with them, like closing a book and opening it at the same page. Progress since your last game save is lost, so save in the game first. Use it after a change that applies at the next start."],
        super::SAVE_NEXT => ["Speichert diese Einstellungen für den nächsten Start. Jede Änderung wird ohnehin sofort gespeichert, das hier geht nur sicher, wie zweimal auf Speichern drücken. Das Spiel läuft weiter.",
              "Saves these settings for the next start. Every change is already saved as you make it, so this only makes sure, like pressing save twice. The game keeps running."],
        super::PRELOAD => ["Speichert, beendet das Spiel, baut alle Shader vorab und startet es neu. Wie sonntags für die ganze Woche vorkochen: dauert einmal lange (Minuten bis viel länger, je nach Hardware), danach muss beim Spielen nichts mehr gebaut werden, also weniger Ruckler. Ein späteres Update kann es wieder nötig machen. Zweimal Enter.",
              "Saves, closes the game, builds every shader ahead, then starts it again. Like cooking all the week's meals on Sunday: it takes long once (minutes up to much longer, depending on hardware), then nothing has to be made while you play, so fewer stutters. A later update may need it again. Press Enter twice."],
        super::CLEAR => ["Speichert, beendet das Spiel, löscht die bisher gebauten Shader und Pipelines und startet neu. Wie eine Vorratskammer ausräumen: hilft, wenn etwas Gelagertes verdorben ist (kaputtes Bild nach einem Update). Der erste Start danach kann Bildteile auslassen: noch einmal starten oder vorab bauen. Spielstände bleiben. Zweimal Enter.",
              "Saves, closes the game, deletes the shaders and pipelines made so far, and restarts. Like clearing out a pantry: it helps when something stored has gone bad (a broken picture after an update). The first start after it may miss parts of the picture: start once more, or preload. Game saves are kept. Press Enter twice."],
        super::RESET => ["Löscht deine gespeicherten Einstellungen: beim nächsten Start gelten wieder die Standards des Launchers, wie ein Zurücksetzen auf Werkseinstellungen, nur für dieses Menü. Spielstände und die Einstellungen des Spiels selbst bleiben.",
              "Deletes your saved settings: the launcher's defaults come back at the next start, like a factory reset for this menu only. Your game saves and the game's own settings are kept."],
        super::EXPORT => ["Packt deinen Spielstand als ZIP in den Ordner Saves neben game_scarlett_master.exe, wie eine Seite kopieren, um sie zu verschenken. Das ZIP weitergeben, um deinen Fortschritt zu teilen. Dein Spielstand bleibt, wie er ist; die Einstellungen des Spiels sind nicht im ZIP.",
              "Zips your game save into the folder Saves beside game_scarlett_master.exe, like photocopying a page to give away. Send that zip to share your progress. Your save stays as it is; the game's settings are not in the zip."],
        super::IMPORT => ["Öffnet die Liste der Spielstand-ZIPs in Saves. Eines wählen und zweimal Enter: das Spiel startet damit neu. Wie eine Speicherkarte tauschen: dein alter Spielstand wird vorher als ZIP in Saves gesichert, er bleibt also. Die Einstellungen des Spiels bleiben auch.",
              "Opens the list of save zips in Saves. Pick one and press Enter twice: the game restarts with it. Like swapping a memory card: your old save is zipped into Saves first, so it is kept. Your game settings are kept too."],
        super::SAVE_PROFILE => ["Schreibt alle hier gezeigten Einstellungen in Profil 1 (victory-profile-1.txt neben der Einstellungsdatei), wie eine Sitzposition im Auto speichern. Gespeicherte Einstellungen und Spielstände ändern sich nicht.",
              "Writes every setting shown here into profile 1 (victory-profile-1.txt beside the settings file), like storing a seat position in a car. Your saved settings and game saves do not change."],
        super::LOAD_PROFILE => ["Setzt alle Einstellungen auf den Stand von Profil 1 und speichert sie, wie die Sitzspeicher-Taste drücken. Was nicht LIVE ist, wirkt erst beim nächsten Start, also danach neu starten.",
              "Sets every setting to what profile 1 holds and saves it, like pressing the seat memory button. What is not LIVE applies at the next start, so restart afterwards."],
        super::SAVE_QUIT => ["Speichert diese Einstellungen und beendet das Spiel, wie den Laden abschließen: beim nächsten Start gilt alles Gespeicherte. Fortschritt seit dem letzten Spielstand geht verloren, also vorher im Spiel speichern.",
              "Saves these settings and closes the game, like locking up the shop: the next start has everything saved. Progress since your last game save is lost, so save in the game first."],
        _ => ["Schließt dieses Menü und kehrt ins Spiel zurück. Änderungen sind schon gespeichert. F1 oder Esc tun dasselbe.",
              "Closes this menu and goes back to the game. Changes are already saved. F1 or Esc does the same."],
    }
}
