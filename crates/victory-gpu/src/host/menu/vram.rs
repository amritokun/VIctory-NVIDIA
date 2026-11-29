//! VRAM PRESETS (F1): the switches that size what the layer keeps in the graphics card's memory,
//! set for a card's size in one go, or one by one on VRAM MANUAL (EXPERT).
//!
//! The first page has two tiles, NVIDIA and AMD (Left/Right), a line with the card DXGI reports
//! (`DedicatedVideoMemory` of the adapter with the most), STANDARD, the list of cards of the tile
//! picked with their memory, MANUAL (EXPERT) and BACK. Enter on a card sets the preset of its size
//! ([`PRESETS`]): every switch of [`SETTINGS`] to the preset's value or to STANDARD. STANDARD takes
//! every one of them out of the settings file, so the launcher's and the build's own values apply
//! again, as they did before this page existed: nothing changes until a preset is picked.
//!
//! VRAM MANUAL (EXPERT) lists [`SETTINGS`] as a BIOS page does: the name on the left, the value on
//! the right, the long note under the list (what it does, the default and the value now, what this
//! start was given, and the presets' values for 8, 10, 12, 16 and 32 GB, each marked measured or a
//! start value not measured). A number moves by its step with Left/Right (past either end:
//! STANDARD) and Enter opens an input for one typed (digits only: every value here is whole, so a
//! point or comma is refused, as GAME SETTINGS refuses them for its whole numbers).
//!
//! Every switch here is read by the build (`switch_has_a_reader`); each change is saved at once
//! into the settings file (`store`) and applies at the next start, as the switches are read once.

use std::path::PathBuf;

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_BACK, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP};

use super::i18n::{Lang, tr};
use super::pages::{self, Done};
use super::store;

/// The main page's line that opens this page: a setting of one value, never saved.
pub(super) const VAR: &str = "VICTORY_MENU_VRAM_PRESETS";

pub(super) const ABOUT_ITEM: [&str; 3] = [
    "ENTER OPENS PRESETS FOR THE CARD'S MEMORY (AMD, NVIDIA,",
    "DETECTED CARD) AND VRAM MANUAL (EXPERT). STANDARD CHANGES",
    "NOTHING. APPLIES AT THE NEXT START.",
];

#[rustfmt::skip]
pub(super) const HELP_ITEM: [&str; 2] = [
    "Enter öffnet Voreinstellungen für den Grafikspeicher: Kacheln AMD und NVIDIA, darunter Karten mit ihrem Speicher, die erkannte Karte zuerst. Eine Karte wählen setzt alle Speicherschalter passend zu ihrer Größe, wie ein Koffer, den man für eine Reise passend packt. VRAM MANUELL (EXPERTE) zeigt jeden Schalter einzeln. STANDARD, die Vorgabe, ändert nichts. Wirkt beim nächsten Start.",
    "Enter opens presets for the graphics card's memory: tiles AMD and NVIDIA, under them cards with their memory, the one detected first. Picking a card sets every memory switch to suit its size, like packing a suitcase to suit a trip. VRAM MANUAL (EXPERT) shows each switch on its own. STANDARD, the default, changes nothing. Applies at the next start."];

/// What a setting takes: one of some values, or a whole number from `min` to `max` in `unit`.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Choice(&'static [(&'static str, &'static str)]),
    Number { min: u64, max: u64, step: u64, start: u64, unit: &'static str },
}

/// A switch of the expert page: its variable, its name, what it takes, what STANDARD means for it
/// (the launcher's and the build's own), and its note (German, English).
pub(super) struct Setting {
    pub(super) var: &'static str,
    pub(super) label: &'static str,
    pub(super) kind: Kind,
    pub(super) standard: &'static str,
    pub(super) help: [&'static str; 2],
}

const OFF_ON: &[(&str, &str)] = &[("0", "OFF"), ("1", "ON")];

/// The switches, as the code reads them (file and line in each note's source comment).
#[rustfmt::skip]
pub(super) const SETTINGS: &[Setting] = &[
    // host.rs `video_memory`: min(DXGI Budget, this), at least 2048.
    Setting { var: "VICTORY_VRAM_BUDGET_MB", label: "VRAM BUDGET CAP (MB)", standard: "DXGI BUDGET",
        kind: Kind::Number { min: 2048, max: 65536, step: 512, start: 8192, unit: "MB" },
        help: [
            "Obergrenze für das Grafikspeicher-Budget, das Windows dem Spiel gibt (DXGI). Fast alles hier richtet sich danach: die Texturgrenze, die Pufferkopien auf der Karte, die Reserve für Renderziele. Wie ein Haushaltsgeld, das man sich selbst kleiner setzt, damit für anderes etwas bleibt (Browser, Aufnahme, zweiter Bildschirm). Kleiner: andere Programme haben Platz, das Spiel weniger Texturen auf der Karte. Größer als das echte Budget wirkt nicht, es gilt das Kleinere. Mindestens 2048.",
            "A cap on the graphics memory budget Windows gives the game (DXGI). Nearly everything here follows from it: the texture line, the buffer copies on the card, the render target reserve. Like an allowance you set lower yourself so something is left for the rest (a browser, recording, a second screen). Lower: other programs have room, the game fewer textures on the card. Higher than the real budget does nothing, the lower one counts. At least 2048."] },
    // resource.rs `room_line`: budget/100*p, clamped 50-97.
    Setting { var: "VICTORY_TEXTURE_ROOM_PERCENT", label: "TEXTURE ROOM (% OF BUDGET)", standard: "90-95 (WITH FG 74-86)",
        kind: Kind::Number { min: 50, max: 97, step: 1, start: 85, unit: "%" },
        help: [
            "Bis zu diesem Anteil des Budgets legt die Schicht Texturen auf der Karte an; darüber warten neue, und alte ungenutzte werden freigegeben. Wie ein Regal, das man nur bis zur Markierung füllt, damit noch Platz zum Greifen bleibt. Ohne Wert gilt 90 bis 95 Prozent; mit Zwischenbildern setzen die Launcher 86, 80 oder 74, weil die Zwischenbilder 1.5 bis 2 GB brauchen. Achtung: ein Wert hier ersetzt diese Rechnung, auch mit Zwischenbildern. Zu hoch kann den Speicher überlaufen lassen (Ruckler, keine Zwischenbilder).",
            "Up to this share of the budget the layer makes textures on the card; above it new ones wait and old unused ones are freed. Like a shelf you fill only to the mark so there is room left to reach in. Without a value it is 90 to 95 percent; with frame generation the launchers set 86, 80 or 74, as frame generation needs 1.5 to 2 GB. Mind: a value here replaces that sum, also with frame generation. Too high can overflow the memory (stutter, no generated frames)."] },
    // draw.rs: bytes of textures a frame's pass may stage and upload.
    Setting { var: "VICTORY_TEXTURE_STAGE_MB", label: "TEXTURE UPLOAD PER FRAME (MB)", standard: "96-384 BY BUDGET",
        kind: Kind::Number { min: 16, max: 1024, step: 16, start: 192, unit: "MB" },
        help: [
            "So viele MB Texturen darf ein Bild höchstens zur Karte hochladen. Ohne Wert nach Budget: bis 6 GB 96, bis 12 GB 192, bis 20 GB 256, darüber 384 MB (bei wenig PC-Speicher höchstens 128). Wie die Zahl der Kisten, die ein Lieferwagen je Fahrt mitnimmt: mehr füllt das Bild schneller mit scharfen Texturen, kostet aber je Bild mehr Zeit. Bei 192 MB je Bild dauerte es in einem Lauf 2 bis 3 Minuten, bis 22000 fällige Texturen da waren.",
            "The most MB of textures a frame may upload to the card. Without a value by budget: up to 6 GB 96, up to 12 GB 192, up to 20 GB 256, above that 384 MB (at most 128 with little PC memory). Like the number of crates a van takes each trip: more fills the picture with sharp textures sooner, but costs more time each frame. At 192 MB a frame one run took 2 to 3 minutes until 22000 textures due were there."] },
    // draw.rs: a time limit of the texture pass on the recording thread.
    Setting { var: "VICTORY_TEXTURE_STAGE_MS", label: "TEXTURE PASS TIME (MS)", standard: "LAUNCHER 32 OR 24",
        kind: Kind::Number { min: 4, max: 250, step: 4, start: 32, unit: "MS" },
        help: [
            "Wie viele Millisekunden der Texturdurchgang je Bild höchstens arbeitet. Das ist Prozessorzeit, kein Speicher, und hängt nicht von der Kartengröße ab. play-foxhound.ps1 setzt 32, victory play 24, ohne Launcher gilt 250. Wie eine Eieruhr für eine Aufgabe: kürzer hält das Bild flüssig, Texturen kommen langsamer; länger umgekehrt. Ein Lauf brauchte 1.6 bis 2.2 Sekunden je Bild für 192 MB, darum die Grenze.",
            "How many milliseconds the texture pass works each frame at most. This is CPU time, not memory, and does not depend on the card's size. play-foxhound.ps1 sets 32, victory play 24, without a launcher it is 250. Like an egg timer for a chore: shorter keeps frames smooth while textures come slower; longer the other way round. One run took 1.6 to 2.2 seconds a frame for 192 MB, hence the limit."] },
    // tiles.rs: reserved (tiled) textures, only the levels held get memory.
    Setting { var: "VICTORY_LEVELS_ON_DEMAND", label: "MIP LEVELS ON DEMAND", standard: "PS1 AUTO, PLAY OFF",
        kind: Kind::Choice(&[("0", "OFF"), ("1", "ON"), ("auto", "AUTO (8 GB OR LESS)")]),
        help: [
            "AN: Texturen bekommen nur für die Detailstufen Kartenspeicher, die das Spiel gerade hält, in 64-KB-Kacheln, wie ein Buch, von dem man nur die gelesenen Kapitel druckt. Spart Grafikspeicher. AUTO schaltet es bei einem Budget von 8 GB oder weniger ein. play-foxhound.ps1 nimmt AUTO; victory play hat es aus, weil Blätter flackerten. Braucht Tiled Resources Stufe 2. Schaltet die Stufenkopie (HELD LEVELS) ab.",
            "ON: textures get card memory only for the detail levels the game holds right now, in 64 KB tiles, like printing only the chapters of a book you read. Saves graphics memory. AUTO turns it on with a budget of 8 GB or less. play-foxhound.ps1 takes AUTO; victory play has it off because foliage flickered. Needs tiled resources tier 2. Turns the level copy (HELD LEVELS) off."] },
    // pool.rs: textures of 64 KiB and less at 4 KiB multiples in the pool.
    Setting { var: "VICTORY_POOL_SMALL", label: "SMALL TEXTURES AT 4 KB", standard: "PS1 ON, PLAY OFF",
        kind: Kind::Choice(&[("0", "OFF (64 KB STEPS)"), ("1", "ON (4 KB STEPS)")]),
        help: [
            "AN: kleine Texturen (64 KB und weniger) liegen in 4-KB-Schritten im Speicherpool statt in 64-KB-Schritten, wie kleine Pakete in kleine Fächer statt jedes in ein großes. Gemessen: RTX 2060 (6 GB), Series S, etwa 800 MB weniger auf der Karte und etwa 13 statt 10 Bilder je Sekunde; RTX 5070 Ti (16 GB): Texturen 1.52 statt 2.24 GB. play-foxhound.ps1 hat es an, victory play aus, weil dort Bäume aufblitzten.",
            "ON: small textures (64 KB and less) sit in the memory pool at 4 KB steps instead of 64 KB steps, like small parcels in small pigeonholes instead of each in a big one. Measured: RTX 2060 (6 GB), Series S, about 800 MB less on the card and about 10 to 13 frames a second; RTX 5070 Ti (16 GB): textures 1.52 instead of 2.24 GB. play-foxhound.ps1 has it on, victory play off, as trees flashed there."] },
    // resource.rs: slot eviction (both launchers set VICTORY_SLOT_EVICT=1) starts above this.
    Setting { var: "VICTORY_SLOT_EVICT_PERCENT", label: "FREE IDLE TEXTURES FROM (%)", standard: "85",
        kind: Kind::Number { min: 50, max: 97, step: 1, start: 85, unit: "%" },
        help: [
            "Ab diesem Anteil des Budgets gibt die Schicht Texturen frei, die eine Weile nicht benutzt wurden (4 bis 15 Sekunden, über dem Budget 3); sie werden bei Bedarf aus dem Spielspeicher neu gemacht. Wie ein Kühlschrank, den man ab einem Füllstand ausräumt. Niedriger hält mehr frei, macht aber öfter Texturen neu (kurz unscharf). Höher behält mehr. Wirkt, weil beide Launcher die Freigabe (SLOT EVICT) einschalten; nie über der Texturgrenze.",
            "Above this share of the budget the layer frees textures not used for a while (4 to 15 seconds, 3 over budget); they are made again from the game's memory when needed. Like clearing out a fridge once it is this full. Lower keeps more free but remakes textures more often (blurry for a moment). Higher keeps more. Works because both launchers turn the freeing (SLOT EVICT) on; never above the texture line."] },
    Setting { var: "VICTORY_SLOT_EVICT_MB", label: "FREED PER SWEEP (MB)", standard: "256",
        kind: Kind::Number { min: 16, max: 2048, step: 16, start: 256, unit: "MB" },
        help: [
            "So viele MB gibt ein Durchgang des Freigebens höchstens frei (über dem Budget mindestens 768). Wie viele Säcke man bei einem Gang zum Container mitnimmt: mehr schafft schneller Platz, auf einmal freigegebene Texturen kommen aber auch auf einmal wieder. Nur mit der Freigabe ab FREE IDLE TEXTURES FROM.",
            "The most MB one sweep of freeing gives back (at least 768 over budget). Like how many bags you carry to the bin in one go: more makes room sooner, but textures freed at once also come back at once. Only with the freeing from FREE IDLE TEXTURES FROM."] },
    // resource.rs: idle copies over this size are freed by the sweep (never refused).
    Setting { var: "VICTORY_TEXTURE_SOFT_MB", label: "SOFT TEXTURE CAP (MB)", standard: "OFF",
        kind: Kind::Number { min: 256, max: 65536, step: 256, start: 4096, unit: "MB" },
        help: [
            "Liegen mehr MB Texturen auf der Karte, gibt die Schicht solche frei, die 5 Sekunden ungenutzt waren, bis wieder darunter; neue werden nie abgelehnt. Wie ein Schrank mit einer Wunschgrenze: man räumt aus, kauft aber trotzdem ein. Standard: aus. Nützlich, um Platz für andere Programme zu lassen. Eine feste Grenze (TEXTURE_BUDGET_MB) gibt es hier bewusst nicht: 5000 MB machten das Cafe schwarz.",
            "With more MB of textures on the card, the layer frees those idle for 5 seconds until it is below again; new ones are never refused. Like a wardrobe with a wished-for limit: you clear it out but still go shopping. Default: off. Useful to leave room for other programs. A hard cap (TEXTURE_BUDGET_MB) is left out on purpose: 5000 MB turned the cafe black."] },
    // resource.rs: allowance above the line for slots that draw black until they have a texture.
    Setting { var: "VICTORY_TEXTURE_FIRST_UPLOAD_MB", label: "FIRST UPLOAD EXTRA (MB)", standard: "128",
        kind: Kind::Number { min: 0, max: 512, step: 32, start: 128, unit: "MB" },
        help: [
            "Extra Platz über der Texturgrenze nur für Texturen, die noch nie da waren und bis dahin schwarz zeichnen, etwa Gesichter. Höchstens bis 80 Prozent des Budgets. Wie ein Notsitz für Gäste ohne Platzkarte. 0: die alte, strenge Grenze. Mehr: weniger schwarze Stellen beim Laden, etwas mehr Speicher.",
            "Extra room above the texture line only for textures never there before, which draw black until then, such as faces. At most up to 80 percent of the budget. Like a spare seat for guests without a ticket. 0: the old strict line. More: fewer black spots while loading, a little more memory."] },
    Setting { var: "VICTORY_FACE_HEADROOM_MB", label: "FACE HEADROOM (MB)", standard: "256",
        kind: Kind::Number { min: 0, max: 512, step: 32, start: 256, unit: "MB" },
        help: [
            "Platz, der innerhalb der Texturgrenze für die ersten Texturen solcher Stellen frei bleibt, die bis dahin schwarz zeichnen (Gesichter). Eine feste Menge, auf kleinen Karten also ein größerer Anteil. Wie ein freigehaltener Parkplatz für den Notarzt. Weniger gibt anderen Texturen Platz, mehr schützt vor schwarzen Gesichtern.",
            "Room kept free inside the texture line for the first textures of places that draw black until then (faces). A fixed amount, so a bigger share on small cards. Like a parking space kept free for the doctor. Less gives other textures room, more guards against black faces."] },
    // resource.rs: set, it is a flat reserve; unset, 1.5 x the highest render target total.
    Setting { var: "VICTORY_CARD_ROOM_FOR_TARGETS_MB", label: "RENDER TARGET RESERVE (MB)", standard: "BY PEAK USE",
        kind: Kind::Number { min: 0, max: 8192, step: 128, start: 2560, unit: "MB" },
        help: [
            "Grafikspeicher, den die Texturen für Renderziele des Spiels freilassen. Ohne Wert misst die Schicht: 1.5 mal das Meiste, das Renderziele bisher hielten. Mit Wert ist es eine feste Reserve, die nach RESERVE ENDS AFTER fällt. Wie ein Tisch, den man für Gäste freihält: misst man, wie viele kommen, oder hält man immer acht Plätze frei. Gemessen auf einer RTX 4060 Laptop (8 GB): fest 3072 hielt 2675 MB frei und ließ Gesichter schwarz; gemessen hielt sie 195 MB.",
            "Graphics memory the textures leave free for the game's render targets. Without a value the layer measures: 1.5 times the most render targets held so far. With a value it is a flat reserve that drops after RESERVE ENDS AFTER. Like keeping a table free for guests: count who comes, or always keep eight seats. Measured on an RTX 4060 Laptop (8 GB): a flat 3072 kept 2675 MB and left faces black; measuring kept 195 MB."] },
    Setting { var: "VICTORY_CARD_ROOM_FOR_TARGETS_SETTLE_MS", label: "RESERVE ENDS AFTER (MS)", standard: "20000",
        kind: Kind::Number { min: 0, max: 120000, step: 1000, start: 20000, unit: "MS" },
        help: [
            "Nur mit einem Wert bei RENDER TARGET RESERVE: die feste Reserve fällt auf 0, sobald die Renderziele ein Viertel davon halten und so lange nicht mehr um 64 MB gewachsen sind. 0: sie bleibt den ganzen Lauf. Wie ein reservierter Tisch, der nach einer Weile freigegeben wird, wenn alle Gäste da sind. Ohne Reserve-Wert ohne Wirkung.",
            "Only with a value in RENDER TARGET RESERVE: the flat reserve drops to 0 once render targets hold a quarter of it and have not grown by 64 MB for this long. 0: it stays the whole run. Like a reserved table given away after a while once all guests are there. No effect without a reserve value."] },
    // shadow.rs: the most bytes of card copies of the title's buffers.
    Setting { var: "VICTORY_CARD_BUFFERS_MB", label: "BUFFER COPIES ON CARD (MB)", standard: "512-8192 BY BUDGET",
        kind: Kind::Number { min: 0, max: 16384, step: 128, start: 2048, unit: "MB" },
        help: [
            "So viele MB Kopien von Spielpuffern dürfen auf der Karte liegen; der Rest bleibt im PC-Speicher, wo der Prozessor sie nach Schreibzugriffen der Shader durchsucht (langsam). Ohne Wert nach Budget: bis 12 GB 18 Prozent (512 bis 2048), bis 20 GB 2048, darüber ein Viertel (bis 8192). Wie Werkzeug in der Werkstatt statt im Keller. Gemessen: eine RTX 5080 nutzte 925 MB von 2048.",
            "How many MB of copies of the game's buffers may sit on the card; the rest stays in the PC's memory, where the CPU searches them for shader writes (slow). Without a value by budget: up to 12 GB 18 percent (512 to 2048), up to 20 GB 2048, above that a quarter (up to 8192). Like tools in the workshop instead of the cellar. Measured: an RTX 5080 used 925 MB of 2048."] },
    // shadow.rs: card copies of the title's windows (vertices, indices, constants).
    Setting { var: "VICTORY_CARD_WINDOWS_MB", label: "WINDOW COPIES ON CARD (MB)", standard: "0-5120 BY BUDGET",
        kind: Kind::Number { min: 0, max: 16384, step: 128, start: 1024, unit: "MB" },
        help: [
            "Grafikspeicher für Kopien von Spielspeicher außerhalb der Puffer (Ecken, Indizes, Konstanten), damit Shader sie nicht über den Bus lesen. Ohne Wert nach Budget: unter 8 GB 0, 8 bis 12 GB 9 Prozent (bis 1024), darüber 2560, ab 20 GB 5120. Wie Zutaten im Kühlschrank der Küche statt im Laden um die Ecke. Gemessen: 1024 auf einer RTX 4070 SUPER hob das Spiel von 3 auf 21 bis 25 Bilder je Sekunde.",
            "Graphics memory for copies of the game's memory outside buffers (vertices, indices, constants), so shaders do not read them over the bus. Without a value by budget: below 8 GB 0, 8 to 12 GB 9 percent (up to 1024), above that 2560, from 20 GB 5120. Like ingredients in the kitchen's fridge instead of the shop round the corner. Measured: 1024 on an RTX 4070 SUPER took the game from 3 to 21-25 frames a second."] },
    // shadow.rs `arena_card_most`: ray tracing arenas by address on the card.
    Setting { var: "VICTORY_MEMORY_CARD_MB", label: "RAY TRACING ARENAS (MB)", standard: "4096",
        kind: Kind::Number { min: 0, max: 16384, step: 128, start: 4096, unit: "MB" },
        help: [
            "Höchstens so viele MB Raytracing-Speicher (die Strukturen, durch die Strahlen laufen) liegen auf der Karte; der Rest bleibt im PC-Speicher. Nur mit RAYTRACING an. Wie die Zahl der Bücher am Arbeitsplatz statt im Archiv. Auf einer RTX 3070 (8 GB) wurde 768 benutzt (Issue 971); dort lief die Karte aber trotzdem über, bis die Texturgrenze auch hierfür galt. Kleinere Karten brauchen eher weniger.",
            "At most this many MB of ray tracing memory (the structures rays run through) sit on the card; the rest stays in the PC's memory. Only with RAY TRACING on. Like how many books stay at the desk instead of the archive. On an RTX 3070 (8 GB) 768 was used (issue 971); the card still overran there until the texture line held for this too. Smaller cards likely want less."] },
    // pool.rs `spare_kept`: empty 64 MiB texture blocks kept while under 85 % of the budget.
    Setting { var: "VICTORY_SPARE_BLOCKS", label: "EMPTY BLOCKS KEPT (64 MB)", standard: "64",
        kind: Kind::Number { min: 2, max: 64, step: 2, start: 64, unit: "BLOCKS" },
        help: [
            "So viele leere 64-MB-Texturblöcke behält die Schicht, solange die Karte unter 85 Prozent des Budgets ist, damit neue Texturen sofort Platz haben. 64 Blöcke sind 4 GB, und Windows zählt sie gegen den PC-Speicher. Wie leere Kisten im Lager für die nächste Lieferung. Weniger gibt Speicher zurück, kann aber neue Blöcke öfter nötig machen. Mindestens 2.",
            "How many empty 64 MB texture blocks the layer keeps while the card is below 85 percent of its budget, so new textures have room at once. 64 blocks are 4 GB, and Windows counts them against the PC's memory. Like empty crates in the store room for the next delivery. Fewer gives memory back but may need new blocks more often. At least 2."] },
    Setting { var: "VICTORY_SPARE_SCALE", label: "EMPTY BLOCKS BY BUDGET", standard: "OFF",
        kind: Kind::Choice(OFF_ON),
        help: [
            "AN: die leeren Texturblöcke werden auf ein Zweiunddreißigstel des Budgets begrenzt, auf einer 8-GB-Karte also etwa 3 bis 4 statt bis zu 64. Wie ein Lager, dessen Kistenzahl zur Ladengröße passt. Gibt kleinen Karten Speicher zurück. Standard: aus.",
            "ON: the empty texture blocks are held to a thirty-second of the budget, so about 3 to 4 instead of up to 64 on an 8 GB card. Like a store room whose crate count suits the shop's size. Gives small cards memory back. Default: off."] },
    // host.rs: D3D12_RESIDENCY_PRIORITY_MAXIMUM for memory used every frame.
    Setting { var: "VICTORY_RESIDENCY_HIGH", label: "KEEP FRAME MEMORY ON CARD", standard: "OFF",
        kind: Kind::Choice(OFF_ON),
        help: [
            "AN: Speicher, den jedes Bild braucht (Kartenpuffer, Renderziele, Tiefe), bekommt bei Windows höchste Priorität; wird das Budget knapp, wandern zuerst einfache Texturen in den PC-Speicher. Wie die wichtigsten Akten, die nie ins Archiv dürfen. Wirkt nur, wenn die Karte über ihrem Budget ist, also eher auf kleinen Karten. Standard: aus.",
            "ON: memory every frame needs (card buffers, render targets, depth) gets Windows' highest priority; when the budget runs short, plain textures move to the PC's memory first. Like the key files that may never go to the archive. Works only while the card is over its budget, so mostly on small cards. Default: off."] },
];

/// A preset: for cards of `gb`, each switch it sets, its value, and whether that value was
/// measured (in a run cited in the switch's note) or is a start value, not measured. Every other
/// switch of [`SETTINGS`] is STANDARD.
pub(super) struct Preset {
    pub(super) gb: u8,
    pub(super) values: &'static [(&'static str, &'static str, bool)],
}

#[rustfmt::skip]
pub(super) const PRESETS: &[Preset] = &[
    Preset { gb: 6, values: &[("VICTORY_POOL_SMALL", "1", true), ("VICTORY_LEVELS_ON_DEMAND", "auto", false), ("VICTORY_MEMORY_CARD_MB", "768", false), ("VICTORY_SPARE_SCALE", "1", false), ("VICTORY_RESIDENCY_HIGH", "1", false), ("VICTORY_SLOT_EVICT_PERCENT", "80", false)] },
    Preset { gb: 8, values: &[("VICTORY_POOL_SMALL", "1", false), ("VICTORY_LEVELS_ON_DEMAND", "auto", false), ("VICTORY_MEMORY_CARD_MB", "768", false), ("VICTORY_SPARE_SCALE", "1", false), ("VICTORY_RESIDENCY_HIGH", "1", false), ("VICTORY_SLOT_EVICT_PERCENT", "82", false)] },
    Preset { gb: 10, values: &[("VICTORY_POOL_SMALL", "1", false), ("VICTORY_MEMORY_CARD_MB", "1536", false), ("VICTORY_SPARE_SCALE", "1", false)] },
    Preset { gb: 12, values: &[("VICTORY_POOL_SMALL", "1", false), ("VICTORY_MEMORY_CARD_MB", "2048", false), ("VICTORY_SPARE_SCALE", "1", false)] },
    Preset { gb: 16, values: &[("VICTORY_POOL_SMALL", "1", true)] },
    Preset { gb: 24, values: &[("VICTORY_SLOT_EVICT_PERCENT", "88", false), ("VICTORY_TEXTURE_FIRST_UPLOAD_MB", "256", false)] },
    Preset { gb: 32, values: &[("VICTORY_SLOT_EVICT_PERCENT", "90", false), ("VICTORY_TEXTURE_FIRST_UPLOAD_MB", "256", false), ("VICTORY_TEXTURE_STAGE_MB", "512", false)] },
];

/// The preset for a card of `gb`: the largest at or below it (the smallest for less).
pub(super) fn preset(gb: u8) -> &'static Preset {
    PRESETS.iter().rev().find(|p| p.gb <= gb).unwrap_or(&PRESETS[0])
}

/// A card of the list: its name and memory.
pub(super) struct Gpu {
    pub(super) name: &'static str,
    pub(super) gb: u8,
}

/// Current and common cards to 2026 (desktop, and laptops as `LAPTOP`).
#[rustfmt::skip]
pub(super) const NVIDIA: &[Gpu] = &[
    Gpu { name: "GTX 1660 SUPER", gb: 6 }, Gpu { name: "GTX 1080 TI", gb: 11 },
    Gpu { name: "RTX 2060", gb: 6 }, Gpu { name: "RTX 2060 12GB", gb: 12 }, Gpu { name: "RTX 2060 SUPER", gb: 8 },
    Gpu { name: "RTX 2070", gb: 8 }, Gpu { name: "RTX 2070 SUPER", gb: 8 }, Gpu { name: "RTX 2080", gb: 8 },
    Gpu { name: "RTX 2080 SUPER", gb: 8 }, Gpu { name: "RTX 2080 TI", gb: 11 },
    Gpu { name: "RTX 3050", gb: 8 }, Gpu { name: "RTX 3060", gb: 12 }, Gpu { name: "RTX 3060 8GB", gb: 8 },
    Gpu { name: "RTX 3060 TI", gb: 8 }, Gpu { name: "RTX 3070", gb: 8 }, Gpu { name: "RTX 3070 TI", gb: 8 },
    Gpu { name: "RTX 3080", gb: 10 }, Gpu { name: "RTX 3080 12GB", gb: 12 }, Gpu { name: "RTX 3080 TI", gb: 12 },
    Gpu { name: "RTX 3090", gb: 24 }, Gpu { name: "RTX 3090 TI", gb: 24 },
    Gpu { name: "RTX 4060", gb: 8 }, Gpu { name: "RTX 4060 TI", gb: 8 }, Gpu { name: "RTX 4060 TI 16GB", gb: 16 },
    Gpu { name: "RTX 4070", gb: 12 }, Gpu { name: "RTX 4070 SUPER", gb: 12 }, Gpu { name: "RTX 4070 TI", gb: 12 },
    Gpu { name: "RTX 4070 TI SUPER", gb: 16 }, Gpu { name: "RTX 4080", gb: 16 }, Gpu { name: "RTX 4080 SUPER", gb: 16 },
    Gpu { name: "RTX 4090", gb: 24 },
    Gpu { name: "RTX 5050", gb: 8 }, Gpu { name: "RTX 5060", gb: 8 }, Gpu { name: "RTX 5060 TI", gb: 8 },
    Gpu { name: "RTX 5060 TI 16GB", gb: 16 }, Gpu { name: "RTX 5070", gb: 12 }, Gpu { name: "RTX 5070 TI", gb: 16 },
    Gpu { name: "RTX 5080", gb: 16 }, Gpu { name: "RTX 5090", gb: 32 },
    Gpu { name: "RTX 3060 LAPTOP", gb: 6 }, Gpu { name: "RTX 4050 LAPTOP", gb: 6 }, Gpu { name: "RTX 4060 LAPTOP", gb: 8 },
    Gpu { name: "RTX 4070 LAPTOP", gb: 8 }, Gpu { name: "RTX 4080 LAPTOP", gb: 12 }, Gpu { name: "RTX 4090 LAPTOP", gb: 16 },
    Gpu { name: "RTX 5060 LAPTOP", gb: 8 }, Gpu { name: "RTX 5070 LAPTOP", gb: 8 }, Gpu { name: "RTX 5070 TI LAPTOP", gb: 12 },
    Gpu { name: "RTX 5080 LAPTOP", gb: 16 }, Gpu { name: "RTX 5090 LAPTOP", gb: 24 },
];

#[rustfmt::skip]
pub(super) const AMD: &[Gpu] = &[
    Gpu { name: "RX 5500 XT", gb: 8 }, Gpu { name: "RX 5600 XT", gb: 6 }, Gpu { name: "RX 5700", gb: 8 },
    Gpu { name: "RX 5700 XT", gb: 8 }, Gpu { name: "RX 6500 XT", gb: 4 },
    Gpu { name: "RX 6600", gb: 8 }, Gpu { name: "RX 6600 XT", gb: 8 }, Gpu { name: "RX 6650 XT", gb: 8 },
    Gpu { name: "RX 6700", gb: 10 }, Gpu { name: "RX 6700 XT", gb: 12 }, Gpu { name: "RX 6750 XT", gb: 12 },
    Gpu { name: "RX 6800", gb: 16 }, Gpu { name: "RX 6800 XT", gb: 16 }, Gpu { name: "RX 6900 XT", gb: 16 },
    Gpu { name: "RX 6950 XT", gb: 16 },
    Gpu { name: "RX 7600", gb: 8 }, Gpu { name: "RX 7600 XT", gb: 16 }, Gpu { name: "RX 7700 XT", gb: 12 },
    Gpu { name: "RX 7800 XT", gb: 16 }, Gpu { name: "RX 7900 GRE", gb: 16 }, Gpu { name: "RX 7900 XT", gb: 20 },
    Gpu { name: "RX 7900 XTX", gb: 24 },
    Gpu { name: "RX 9060 XT 8GB", gb: 8 }, Gpu { name: "RX 9060 XT 16GB", gb: 16 }, Gpu { name: "RX 9070 GRE", gb: 12 },
    Gpu { name: "RX 9070", gb: 16 }, Gpu { name: "RX 9070 XT", gb: 16 },
    Gpu { name: "RX 6800M LAPTOP", gb: 12 }, Gpu { name: "RX 7600M XT LAPTOP", gb: 8 }, Gpu { name: "RX 7900M LAPTOP", gb: 16 },
];

/// The card DXGI reports (the adapter with the most memory of its own, no software one): its
/// name as the box shows it, its memory in GB, and whether it is NVIDIA's (else AMD's or other).
pub(super) struct Detected {
    pub(super) name: String,
    pub(super) gb: u8,
    pub(super) nvidia: bool,
    pub(super) amd: bool,
}

/// A card's size in GB from the bytes of its own memory DXGI reports (`DedicatedVideoMemory`),
/// rounded up: a card reports a little less than it is sold with, and the more it has the more is
/// missing. An RTX 5090 (32 GB) reports 32,187 MB, 581 short (dxdiag, 2026-11-29); to the nearest
/// GB that is 31, which showed as `31 GB` and set the 24 GB preset.
fn card_gb(bytes: u64) -> u8 {
    bytes.div_ceil(1 << 30).min(255) as u8
}

fn detect() -> Option<Detected> {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, DXGI_ADAPTER_FLAG_SOFTWARE, IDXGIFactory1};
    let mut best: Option<(u64, Detected)> = None;
    // SAFETY: a factory of our own, adapters only described.
    unsafe {
        let factory = CreateDXGIFactory1::<IDXGIFactory1>().ok()?;
        for i in 0.. {
            let Ok(adapter) = factory.EnumAdapters1(i) else { break };
            let Ok(desc) = adapter.GetDesc1() else { continue };
            let bytes = desc.DedicatedVideoMemory as u64;
            if desc.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 != 0 || bytes < (1 << 30) || best.as_ref().is_some_and(|(b, _)| *b >= bytes) {
                continue;
            }
            let len = desc.Description.iter().position(|&c| c == 0).unwrap_or(desc.Description.len());
            let name = String::from_utf16_lossy(&desc.Description[..len]).trim().to_ascii_uppercase();
            best = Some((bytes, Detected { name: pages::drawable(&name), gb: card_gb(bytes), nvidia: desc.VendorId == 0x10DE, amd: desc.VendorId == 0x1002 }));
        }
    }
    best.map(|(_, d)| d)
}

const TITLE: &str = "VRAM PRESETS (CARD MEMORY)                 ESC GOES BACK";
const KEYS: &str = "UP/DOWN PICK  ENTER SETS  LEFT/RIGHT: NVIDIA OR AMD";
const EXPERT_TITLE: &str = "VRAM MANUAL (EXPERT)                       ESC GOES BACK";
const EXPERT_KEYS: &str = "UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER TYPES A VALUE";
const EXPERT_IDLE: &str = "SAVED AT ONCE. APPLIES AT THE NEXT START";

/// What the page's words are in German (`i18n::tr` reads them beside its own table).
#[rustfmt::skip]
pub(super) const WORDS: &[(&str, &str)] = &[
    ("VRAM PRESETS (CARD MEMORY)                 ESC GOES BACK", "VRAM-VOREINSTELLUNGEN (KARTENSPEICHER)  ESC: ZURÜCK"),
    ("UP/DOWN PICK  ENTER SETS  LEFT/RIGHT: NVIDIA OR AMD", "HOCH/RUNTER WÄHLT  ENTER SETZT  LINKS/RECHTS: NVIDIA, AMD"),
    ("VRAM MANUAL (EXPERT)                       ESC GOES BACK", "VRAM MANUELL (EXPERTE)                   ESC GEHT ZURÜCK"),
    ("UP/DOWN PICK  LEFT/RIGHT CHANGE  ENTER TYPES A VALUE", "HOCH/RUNTER WÄHLT  LINKS/RECHTS ÄNDERT  ENTER: EINGABE"),
    ("SAVED AT ONCE. APPLIES AT THE NEXT START", "SOFORT GESPEICHERT. WIRKT BEIM NÄCHSTEN START"),
    ("DETECTED: {}", "ERKANNT: {}"),
    ("NO CARD DETECTED", "KEINE KARTE ERKANNT"),
    ("STANDARD (NO CHANGE)", "STANDARD (KEINE ÄNDERUNG)"),
    ("MANUAL (EXPERT)", "MANUELL (EXPERTE)"),
    ("ALL TO STANDARD", "ALLE AUF STANDARD"),
    ("BACK TO VRAM PRESETS", "ZURÜCK ZU DEN VRAM-VOREINSTELLUNGEN"),
    ("STANDARD", "STANDARD"),
    ("NOW: {}", "JETZT: {}"),
    ("PRESET {} GB", "VOREINSTELLUNG {} GB"),
    ("PRESET {} GB SET. APPLIES AT THE NEXT START", "VOREINSTELLUNG {} GB GESETZT. WIRKT BEIM NÄCHSTEN START"),
    ("STANDARD SET: NOTHING CHANGES. NEXT START", "STANDARD GESETZT: NICHTS ÄNDERT SICH. NÄCHSTER START"),
    ("{} BLOCKS", "{} BLÖCKE"),
    // The settings' names.
    ("VRAM BUDGET CAP (MB)", "VRAM-BUDGET-GRENZE (MB)"),
    ("TEXTURE ROOM (% OF BUDGET)", "TEXTURPLATZ (% DES BUDGETS)"),
    ("TEXTURE UPLOAD PER FRAME (MB)", "TEXTUR-UPLOAD JE BILD (MB)"),
    ("TEXTURE PASS TIME (MS)", "TEXTUR-DURCHGANG (MS)"),
    ("MIP LEVELS ON DEMAND", "MIP-STUFEN NACH BEDARF"),
    ("SMALL TEXTURES AT 4 KB", "KLEINE TEXTUREN IN 4 KB"),
    ("FREE IDLE TEXTURES FROM (%)", "UNGENUTZTE FREIGEBEN AB (%)"),
    ("FREED PER SWEEP (MB)", "JE DURCHGANG FREI (MB)"),
    ("SOFT TEXTURE CAP (MB)", "WEICHE TEXTURGRENZE (MB)"),
    ("FIRST UPLOAD EXTRA (MB)", "ERST-UPLOAD EXTRA (MB)"),
    ("FACE HEADROOM (MB)", "PLATZ FÜR GESICHTER (MB)"),
    ("RENDER TARGET RESERVE (MB)", "RESERVE RENDERZIELE (MB)"),
    ("RESERVE ENDS AFTER (MS)", "RESERVE ENDET NACH (MS)"),
    ("BUFFER COPIES ON CARD (MB)", "PUFFERKOPIEN AUF KARTE (MB)"),
    ("WINDOW COPIES ON CARD (MB)", "FENSTERKOPIEN AUF KARTE (MB)"),
    ("RAY TRACING ARENAS (MB)", "RAYTRACING-ARENEN (MB)"),
    ("EMPTY BLOCKS KEPT (64 MB)", "LEERE BLÖCKE BEHALTEN (64 MB)"),
    ("EMPTY BLOCKS BY BUDGET", "LEERE BLÖCKE NACH BUDGET"),
    ("KEEP FRAME MEMORY ON CARD", "BILDSPEICHER AUF KARTE HALTEN"),
    // Their values and what STANDARD is for each.
    ("AUTO (8 GB OR LESS)", "AUTO (8 GB ODER WENIGER)"),
    ("OFF (64 KB STEPS)", "AUS (64-KB-SCHRITTE)"),
    ("ON (4 KB STEPS)", "AN (4-KB-SCHRITTE)"),
    ("DXGI BUDGET", "DXGI-BUDGET"),
    ("90-95 (WITH FG 74-86)", "90-95 (MIT FG 74-86)"),
    ("96-384 BY BUDGET", "96-384 NACH BUDGET"),
    ("LAUNCHER 32 OR 24", "LAUNCHER 32 ODER 24"),
    ("PS1 AUTO, PLAY OFF", "PS1 AUTO, PLAY AUS"),
    ("PS1 ON, PLAY OFF", "PS1 AN, PLAY AUS"),
    ("BY PEAK USE", "NACH SPITZENBEDARF"),
    ("512-8192 BY BUDGET", "512-8192 NACH BUDGET"),
    ("0-5120 BY BUDGET", "0-5120 NACH BUDGET"),
];

/// The three lines under the list on the main page, in German (`i18n::about`).
#[rustfmt::skip]
pub(super) const ABOUT: &[(&str, &str)] = &[
    ("ENTER OPENS PRESETS FOR THE CARD'S MEMORY (AMD, NVIDIA,",
     "ENTER ÖFFNET VOREINSTELLUNGEN FÜR DEN KARTENSPEICHER (AMD, NVIDIA, ERKANNTE KARTE) UND VRAM MANUELL (EXPERTE). STANDARD ÄNDERT NICHTS. AB NÄCHSTEM START."),
];

#[rustfmt::skip]
const HELP_TILES: [&str; 2] = [
    "Links/Rechts wählt die Kachel NVIDIA oder AMD; darunter stehen deren Karten mit ihrem Grafikspeicher. Vorgewählt ist der Hersteller der erkannten Karte. Wie im Schuhgeschäft erst das Regal der Marke, dann die Größe.",
    "Left/Right picks the tile NVIDIA or AMD; their cards with their graphics memory are listed below. The maker of the card detected is picked first. Like going to the brand's shelf in a shoe shop first, then the size."];
#[rustfmt::skip]
const HELP_STANDARD: [&str; 2] = [
    "Nimmt jeden Speicherschalter dieser Seite aus der Einstellungsdatei. Dann gelten wieder die Werte des Launchers und der Schicht, die sich zum Teil selbst nach dem Budget der Karte richten, genau wie vor dieser Seite. Wie ein Auto ab Werk. Die Vorgabe.",
    "Takes every memory switch of this page out of the settings file. The launcher's and the layer's own values apply again, some of which follow the card's budget by themselves, just as before this page. Like a car as it left the factory. The default."];
#[rustfmt::skip]
const HELP_MANUAL: [&str; 2] = [
    "Öffnet VRAM MANUELL (EXPERTE): jeder Speicherschalter einzeln, mit Erklärung, Standard, jetzigem Wert und Beispielen für 8 bis 32 GB. Wie die Motorhaube öffnen: nur einen Wert auf einmal ändern und dann testen.",
    "Opens VRAM MANUAL (EXPERT): every memory switch on its own, with a note, its default, its value now and examples for 8 to 32 GB. Like opening the bonnet: change one value at a time, then test."];
#[rustfmt::skip]
const HELP_BACK: [&str; 2] = [
    "Zurück zu den Einstellungen. Was hier gewählt wurde, ist schon gespeichert und wirkt beim nächsten Start.",
    "Back to the settings. What was picked here is saved already and applies at the next start."];
#[rustfmt::skip]
const HELP_ALL_STANDARD: [&str; 2] = [
    "Setzt jeden Schalter dieser Seite auf STANDARD und nimmt ihn aus der Einstellungsdatei, wie STANDARD auf der vorigen Seite.",
    "Sets every switch of this page to STANDARD and takes it out of the settings file, as STANDARD on the page before does."];
#[rustfmt::skip]
const HELP_EXPERT_BACK: [&str; 2] = [
    "Zurück zu den VRAM-Voreinstellungen. Die Werte hier sind schon gespeichert.",
    "Back to the VRAM presets. The values here are saved already."];
#[rustfmt::skip]
const LEGEND: [&str; 2] = ["(G) GEMESSEN, (S) STARTWERT, NICHT GEMESSEN.", "(M) MEASURED, (S) START VALUE, NOT MEASURED."];
#[rustfmt::skip]
const PRESET_NOTE: [&str; 2] = [
    "Alles andere bleibt STANDARD. Startwerte sind Vorschläge aus dem Code, nicht auf jeder Karte gemessen: läuft etwas schlechter, STANDARD wählen.",
    "Everything else stays STANDARD. Start values are suggestions from the code, not measured on every card: if anything runs worse, pick STANDARD."];

/// The cards' sizes the expert notes give examples for.
const EXAMPLES: [u8; 5] = [8, 10, 12, 16, 32];

/// A value as the page shows it in `lang` (`None`: STANDARD).
fn shown(lang: Lang, s: &Setting, value: Option<&str>) -> String {
    let Some(v) = value else { return tr(lang, "STANDARD") };
    match s.kind {
        Kind::Choice(values) => values.iter().find(|(c, _)| *c == v).map_or_else(|| pages::drawable(&v.to_ascii_uppercase()), |(_, l)| tr(lang, l)),
        Kind::Number { unit: "BLOCKS", .. } => tr(lang, &format!("{v} BLOCKS")),
        Kind::Number { unit, .. } => pages::drawable(&format!("{v} {unit}")),
    }
}

/// The expert page, while it is shown.
struct Expert {
    at: usize,
    input: Option<String>,
}

pub(super) struct Page {
    file: Option<PathBuf>,
    /// The value of each of [`SETTINGS`] in the file (`None`: STANDARD, no line).
    values: Vec<Option<String>>,
    nvidia: bool,
    detected: Option<Detected>,
    pub(super) at: usize,
    expert: Option<Expert>,
}

/// The first page's rows: the tiles, the card detected, STANDARD, the cards, MANUAL, BACK.
const TILES: usize = 0;
const DETECTED: usize = 1;
const STANDARD: usize = 2;
const FIRST_CARD: usize = 3;

impl Page {
    pub(super) fn open(file: Option<PathBuf>) -> Page {
        Page::of(file, detect())
    }

    pub(super) fn of(file: Option<PathBuf>, detected: Option<Detected>) -> Page {
        let lines = file.as_deref().map(store::read).unwrap_or_default();
        let values = SETTINGS.iter().map(|s| store::value(&lines, s.var)).collect();
        // NVIDIA's tile unless the card detected is AMD's.
        let nvidia = detected.as_ref().is_none_or(|d| d.nvidia || !d.amd);
        let at = if detected.is_some() { DETECTED } else { STANDARD };
        Page { file, values, nvidia, detected, at, expert: None }
    }

    fn cards(&self) -> &'static [Gpu] {
        if self.nvidia { NVIDIA } else { AMD }
    }

    fn manual(&self) -> usize {
        FIRST_CARD + self.cards().len()
    }

    fn rows(&self) -> usize {
        self.manual() + 2
    }

    /// What the file holds now: STANDARD, a preset, or values set by hand.
    fn state(&self) -> String {
        if self.values.iter().all(Option::is_none) {
            return "STANDARD".to_owned();
        }
        PRESETS
            .iter()
            .find(|p| SETTINGS.iter().zip(&self.values).all(|(s, v)| p.values.iter().find(|(var, ..)| *var == s.var).map(|(_, x, _)| *x) == v.as_deref()))
            .map_or_else(|| "MANUAL (EXPERT)".to_owned(), |p| format!("PRESET {} GB", p.gb))
    }

    /// Writes `changes` and keeps them; the note to say.
    fn save(&mut self, changes: &[(usize, Option<String>)], said: String) -> Done {
        let Some(file) = self.file.as_deref() else { return Done::say("NO FOLDER FOR THE SETTINGS FILE") };
        let put: Vec<(&str, Option<&str>)> = changes.iter().map(|(i, v)| (SETTINGS[*i].var, v.as_deref())).collect();
        if let Err(e) = store::put(file, &put) {
            tracing::warn!(error = %e, "VRAM presets: not saved");
            return Done::say("COULD NOT SAVE THE SETTINGS FILE");
        }
        for (i, v) in changes {
            self.values[*i].clone_from(v);
        }
        tracing::info!(state = self.state(), "VRAM presets: saved for the next start");
        Done::say(said)
    }

    /// Every switch to `preset`'s value, or STANDARD.
    fn apply(&mut self, preset: Option<&Preset>) -> Done {
        let changes: Vec<(usize, Option<String>)> = SETTINGS
            .iter()
            .enumerate()
            .map(|(i, s)| (i, preset.and_then(|p| p.values.iter().find(|(var, ..)| *var == s.var)).map(|(_, v, _)| (*v).to_owned())))
            .collect();
        let said = match preset {
            Some(p) => format!("PRESET {} GB SET. APPLIES AT THE NEXT START", p.gb),
            None => "STANDARD SET: NOTHING CHANGES. NEXT START".to_owned(),
        };
        self.save(&changes, said)
    }

    pub(super) fn key(&mut self, vk: u16) -> Done {
        if self.expert.is_some() {
            return self.expert_key(vk);
        }
        let n = self.rows();
        match vk {
            VK_UP => self.at = (self.at + n - 1) % n,
            VK_DOWN => self.at = (self.at + 1) % n,
            VK_ESCAPE => return Done::back(),
            VK_LEFT | VK_RIGHT if self.at == TILES => {
                self.nvidia = !self.nvidia;
            }
            VK_RETURN => {
                let manual = self.manual();
                return match self.at {
                    TILES => {
                        self.nvidia = !self.nvidia;
                        Done::quiet()
                    }
                    DETECTED => match self.detected.as_ref().map(|d| d.gb) {
                        Some(gb) => self.apply(Some(preset(gb))),
                        None => Done::say("NO CARD DETECTED"),
                    },
                    STANDARD => self.apply(None),
                    at if at == manual => {
                        self.expert = Some(Expert { at: 0, input: None });
                        Done::quiet()
                    }
                    at if at == manual + 1 => Done::back(),
                    at => {
                        let gb = self.cards()[at - FIRST_CARD].gb;
                        self.apply(Some(preset(gb)))
                    }
                };
            }
            _ => {}
        }
        // The list changes length with the tile: the line picked stays within it.
        self.at = self.at.min(self.rows() - 1);
        Done::quiet()
    }

    /// One switch a step on (`step` +1 / -1): a number by its step, past either end STANDARD; a
    /// choice to its next value, round through STANDARD.
    fn step(&mut self, i: usize, step: i64) -> Done {
        let s = &SETTINGS[i];
        let next = match s.kind {
            Kind::Choice(values) => {
                let now = self.values[i].as_deref().and_then(|v| values.iter().position(|(c, _)| *c == v)).map_or(0, |p| p + 1) as i64;
                let n = values.len() as i64 + 1;
                match (now + step).rem_euclid(n) {
                    0 => None,
                    k => Some(values[k as usize - 1].0.to_owned()),
                }
            }
            Kind::Number { min, max, step: by, start, .. } => match self.values[i].as_deref().and_then(|v| v.parse::<u64>().ok()) {
                None => Some(start.to_string()),
                Some(v) => {
                    let to = if step > 0 { v.checked_add(by) } else { v.checked_sub(by) };
                    to.filter(|t| (min..=max).contains(t)).map(|t| t.to_string())
                }
            },
        };
        self.save(&[(i, next)], "SAVED. APPLIES AT THE NEXT START".to_owned())
    }

    /// A typed whole number for switch `i`, checked strictly.
    fn take_typed(&mut self, i: usize, typed: &str) -> Done {
        let Kind::Number { min, max, .. } = SETTINGS[i].kind else { return Done::quiet() };
        if typed.is_empty() {
            return Done::say("EMPTY: TYPE DIGITS");
        }
        match typed.parse::<u64>() {
            Ok(v) if (min..=max).contains(&v) => {
                if let Some(e) = self.expert.as_mut() {
                    e.input = None;
                }
                self.save(&[(i, Some(v.to_string()))], "SAVED. APPLIES AT THE NEXT START".to_owned())
            }
            Ok(_) => Done::say(format!("ONLY {min} TO {max}")),
            Err(_) => Done::say("NOT A NUMBER"),
        }
    }

    fn expert_key(&mut self, vk: u16) -> Done {
        let Some(e) = self.expert.as_mut() else { return Done::quiet() };
        let n = SETTINGS.len() + 2;
        if let Some(typed) = e.input.as_mut() {
            let i = e.at;
            return match vk {
                VK_ESCAPE => {
                    e.input = None;
                    Done::say("INPUT CANCELLED")
                }
                VK_BACK => {
                    typed.pop();
                    Done::quiet()
                }
                VK_RETURN => {
                    let typed = typed.clone();
                    self.take_typed(i, &typed)
                }
                _ => match pages::typed(vk) {
                    Some('.' | ',') => Done::say("WHOLE NUMBER, NO POINT"),
                    Some('-') => Done::say("NO MINUS HERE"),
                    Some(_) if typed.len() >= 6 => Done::say("TOO LONG"),
                    Some(c) => {
                        typed.push(c);
                        Done::quiet()
                    }
                    None => Done::quiet(),
                },
            };
        }
        match vk {
            VK_UP => e.at = (e.at + n - 1) % n,
            VK_DOWN => e.at = (e.at + 1) % n,
            VK_ESCAPE => self.expert = None,
            VK_LEFT | VK_RIGHT if e.at < SETTINGS.len() => {
                let i = e.at;
                return self.step(i, if vk == VK_LEFT { -1 } else { 1 });
            }
            VK_RETURN if e.at < SETTINGS.len() => {
                let i = e.at;
                if matches!(SETTINGS[i].kind, Kind::Choice(_)) {
                    return self.step(i, 1);
                }
                e.input = Some(String::new());
                return Done::say("TYPE A VALUE, ENTER SETS IT, ESC CANCELS");
            }
            VK_RETURN if e.at == SETTINGS.len() => return self.apply(None),
            VK_RETURN => self.expert = None,
            _ => {}
        }
        Done::quiet()
    }

    fn row(&self, lang: Lang, row: usize) -> String {
        let cursor = if row == self.at { '>' } else { ' ' };
        let manual = self.manual();
        let line = match row {
            TILES => if self.nvidia { "[ NVIDIA ]     AMD".to_owned() } else { "  NVIDIA     [ AMD ]".to_owned() },
            DETECTED => match &self.detected {
                Some(d) => tr(lang, &format!("DETECTED: {} {} GB", d.name, d.gb)),
                None => tr(lang, "NO CARD DETECTED"),
            },
            STANDARD => tr(lang, "STANDARD (NO CHANGE)"),
            r if r == manual => tr(lang, "MANUAL (EXPERT)"),
            r if r == manual + 1 => tr(lang, "BACK TO THE SETTINGS"),
            r => {
                let g = &self.cards()[r - FIRST_CARD];
                format!("{:<22} {:>2} GB", g.name, g.gb)
            }
        };
        pages::cut(&format!("{cursor} {line}"))
    }

    fn expert_row(&self, lang: Lang, row: usize, e: &Expert) -> String {
        let cursor = if row == e.at { '>' } else { ' ' };
        let Some(s) = SETTINGS.get(row) else {
            return format!("{cursor} {}", tr(lang, if row == SETTINGS.len() { "ALL TO STANDARD" } else { "BACK TO VRAM PRESETS" }));
        };
        let label = format!("{} ", tr(lang, s.label));
        let value = match (&e.input, row == e.at) {
            (Some(typed), true) => format!("{}: {typed}_", tr(lang, "INPUT")),
            _ => format!("[{}]", shown(lang, s, self.values[row].as_deref())),
        };
        pages::cut(&format!("{cursor} {label:.<31} {value}"))
    }

    /// A preset's values as the description area lists them, in `lang`.
    fn preset_lines(lang: Lang, p: &Preset) -> Vec<String> {
        let mark = |measured: bool| if measured { if lang == Lang::De { "(G)" } else { "(M)" } } else { "(S)" };
        p.values
            .iter()
            .filter_map(|(var, v, measured)| {
                let s = SETTINGS.iter().find(|s| s.var == *var)?;
                Some(pages::cut(&format!("  {}: {} {}", tr(lang, s.label), shown(lang, s, Some(v)), mark(*measured))))
            })
            .collect()
    }

    /// The description area of the first page.
    fn area(&self, lang: Lang) -> Vec<String> {
        let text = |h: [&str; 2]| super::help::text(lang, h).to_owned();
        let manual = self.manual();
        let mut head = vec![tr(lang, &format!("NOW: {}", tr(lang, &self.state()))), String::new()];
        let gb = match self.at {
            DETECTED => self.detected.as_ref().map(|d| d.gb),
            r if (FIRST_CARD..manual).contains(&r) => Some(self.cards()[r - FIRST_CARD].gb),
            _ => None,
        };
        let note = match (self.at, gb) {
            (_, Some(gb)) => {
                let p = preset(gb);
                head.push(if lang == Lang::De {
                    format!("{gb} GB: VOREINSTELLUNG {} GB SETZT:", p.gb)
                } else {
                    format!("{gb} GB: PRESET {} GB SETS:", p.gb)
                });
                head.extend(Self::preset_lines(lang, p));
                head.push(text(LEGEND));
                text(PRESET_NOTE)
            }
            (DETECTED, None) => text(HELP_STANDARD),
            (TILES, _) => text(HELP_TILES),
            (STANDARD, _) => text(HELP_STANDARD),
            (r, _) if r == manual => text(HELP_MANUAL),
            _ => text(HELP_BACK),
        };
        pages::area(head, &note)
    }

    /// The description area of the expert page.
    fn expert_area(&self, lang: Lang, e: &Expert) -> Vec<String> {
        let Some(s) = SETTINGS.get(e.at) else {
            let h = if e.at == SETTINGS.len() { HELP_ALL_STANDARD } else { HELP_EXPERT_BACK };
            return pages::area(vec![tr(lang, &format!("NOW: {}", tr(lang, &self.state()))), String::new()], super::help::text(lang, h));
        };
        let value = self.values[e.at].as_deref();
        let started = std::env::var(s.var).ok().filter(|v| !v.is_empty());
        // The default and the value now, on two lines where one is too short.
        let mut head = super::help::wrap(&tr(lang, &format!("DEFAULT: {}  NOW: {}", tr(lang, s.standard), shown(lang, s, value))), super::COLUMNS as usize);
        head.push(tr(lang, &format!("THIS START: {}", started.as_deref().map_or_else(|| tr(lang, "NOT SET"), |v| shown(lang, s, Some(v))))));
        // The presets' values for the example sizes.
        let mark = |measured: bool| if measured { if lang == Lang::De { " (G)" } else { " (M)" } } else { " (S)" };
        let examples: Vec<String> = EXAMPLES
            .iter()
            .map(|gb| {
                let p = preset(*gb);
                let (v, m) = p.values.iter().find(|(var, ..)| *var == s.var).map_or((None, ""), |(_, v, m)| (Some(*v), mark(*m)));
                format!("{gb} GB: {}{m}", shown(lang, s, v))
            })
            .collect();
        let say = if lang == Lang::De { "BEISPIELE " } else { "EXAMPLES " };
        head.extend(super::help::wrap(&format!("{say}{}.", examples.join(", ")), super::COLUMNS as usize));
        head.push(super::help::text(lang, LEGEND).to_owned());
        pages::area(head, super::help::text(lang, s.help))
    }

    pub(super) fn lines(&self, lang: Lang, note: &str) -> Vec<String> {
        match &self.expert {
            Some(e) => {
                let rows: Vec<String> = (0..SETTINGS.len() + 2).map(|r| self.expert_row(lang, r, e)).collect();
                pages::layout(lang, EXPERT_TITLE, EXPERT_KEYS, &rows, e.at, self.expert_area(lang, e), note, &tr(lang, EXPERT_IDLE))
            }
            None => {
                let rows: Vec<String> = (0..self.rows()).map(|r| self.row(lang, r)).collect();
                let idle = tr(lang, &format!("NOW: {}", tr(lang, &self.state())));
                pages::layout(lang, TITLE, KEYS, &rows, self.at, self.area(lang), note, &idle)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rtx_4060() -> Option<Detected> {
        Some(Detected { name: "NVIDIA GEFORCE RTX 4060".to_owned(), gb: 8, nvidia: true, amd: false })
    }

    fn typing(p: &mut Page, text: &str) -> Option<String> {
        let mut last = None;
        for c in text.chars() {
            let vk = match c {
                '0'..='9' => c as u16,
                '.' => windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_OEM_PERIOD,
                ',' => windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_OEM_COMMA,
                '-' => windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_OEM_MINUS,
                _ => unreachable!(),
            };
            last = p.key(vk).note.or(last);
        }
        last
    }

    fn at(var: &str) -> usize {
        SETTINGS.iter().position(|s| s.var == var).unwrap()
    }

    /// Every switch of the page is read by the build outside the menu: no switch without a reader.
    #[test]
    fn switch_has_a_reader() {
        fn sources(dir: &std::path::Path, out: &mut String) {
            for entry in std::fs::read_dir(dir).unwrap().flatten() {
                let path = entry.path();
                if path.ends_with("menu") {
                    continue;
                }
                if path.is_dir() {
                    sources(&path, out);
                } else if path.extension().is_some_and(|e| e == "rs") && !path.ends_with("menu.rs") {
                    out.push_str(&std::fs::read_to_string(&path).unwrap());
                }
            }
        }
        let mut all = String::new();
        sources(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut all);
        for s in SETTINGS {
            assert!(all.contains(&format!("\"{}\"", s.var)), "{} has no reader", s.var);
        }
    }

    /// The presets: each value one its switch takes, each switch on the page; sizes rising.
    #[test]
    fn presets_hold_values_their_switches_take() {
        for p in PRESETS {
            for (var, v, _) in p.values {
                let s = SETTINGS.iter().find(|s| s.var == *var).unwrap_or_else(|| panic!("{var}"));
                match s.kind {
                    Kind::Choice(values) => assert!(values.iter().any(|(c, _)| c == v), "{var}={v}"),
                    Kind::Number { min, max, .. } => assert!((min..=max).contains(&v.parse::<u64>().unwrap()), "{var}={v}"),
                }
            }
        }
        assert!(PRESETS.windows(2).all(|w| w[0].gb < w[1].gb));
        assert_eq!([4, 6, 8, 10, 11, 12, 16, 20, 24, 32, 48].map(|gb| preset(gb).gb), [6, 6, 8, 10, 10, 12, 16, 16, 24, 32, 32]);
        for s in SETTINGS {
            if let Kind::Number { min, max, step, start, .. } = s.kind {
                assert!(min <= start && start <= max && step > 0, "{}", s.var);
            }
        }
    }

    #[test]
    fn a_preset_sets_every_switch_and_standard_takes_them_out() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victory-settings.txt");
        std::fs::write(&file, "VICTORY_MENU_FPS=60\r\nVICTORY_TEXTURE_STAGE_MS=8\r\n").unwrap();
        let mut p = Page::of(Some(file.clone()), rtx_4060());
        assert_eq!((p.at, p.nvidia), (DETECTED, true));
        assert_eq!(p.state(), "MANUAL (EXPERT)");
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("PRESET 8 GB SET. APPLIES AT THE NEXT START"));
        let lines = store::read(&file);
        assert_eq!(store::value(&lines, "VICTORY_POOL_SMALL").as_deref(), Some("1"));
        assert_eq!(store::value(&lines, "VICTORY_MEMORY_CARD_MB").as_deref(), Some("768"));
        assert!(store::value(&lines, "VICTORY_TEXTURE_STAGE_MS").is_none(), "a preset puts the others to STANDARD");
        assert_eq!(store::value(&lines, "VICTORY_MENU_FPS").as_deref(), Some("60"));
        assert_eq!(p.state(), "PRESET 8 GB");
        // AMD's tile, a 24 GB card.
        p.at = TILES;
        p.key(VK_RIGHT);
        assert!(!p.nvidia);
        p.at = FIRST_CARD + AMD.iter().position(|g| g.name == "RX 7900 XTX").unwrap();
        p.key(VK_RETURN);
        assert_eq!(p.state(), "PRESET 24 GB");
        assert!(store::value(&store::read(&file), "VICTORY_POOL_SMALL").is_none());
        // STANDARD: none of them left, the rest of the file as it was.
        p.at = STANDARD;
        p.key(VK_RETURN);
        let lines = store::read(&file);
        assert!(SETTINGS.iter().all(|s| store::value(&lines, s.var).is_none()));
        assert_eq!(lines, [("VICTORY_MENU_FPS".to_owned(), "60".to_owned())]);
        assert_eq!(p.state(), "STANDARD");
        assert!(p.key(VK_ESCAPE).back);
    }

    #[test]
    fn the_expert_page_steps_types_strictly_and_saves_at_once() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("victory-settings.txt");
        let mut p = Page::of(Some(file.clone()), None);
        assert_eq!(p.at, STANDARD);
        p.at = p.manual();
        p.key(VK_RETURN);
        assert!(p.expert.is_some());
        // A number: STANDARD, then its start value, a step, and past the end STANDARD again.
        let room = at("VICTORY_TEXTURE_ROOM_PERCENT");
        p.expert.as_mut().unwrap().at = room;
        p.key(VK_RIGHT);
        assert_eq!(p.values[room].as_deref(), Some("85"));
        p.key(VK_RIGHT);
        assert_eq!(store::value(&store::read(&file), "VICTORY_TEXTURE_ROOM_PERCENT").as_deref(), Some("86"));
        p.key(VK_RETURN);
        assert_eq!(typing(&mut p, "9.8"), Some("WHOLE NUMBER, NO POINT".to_owned()));
        assert_eq!(typing(&mut p, ","), Some("WHOLE NUMBER, NO POINT".to_owned()));
        assert_eq!(typing(&mut p, "-"), Some("NO MINUS HERE".to_owned()));
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("ONLY 50 TO 97"));
        p.key(VK_BACK);
        p.key(VK_BACK);
        assert_eq!(p.key(VK_RETURN).note.as_deref(), Some("EMPTY: TYPE DIGITS"));
        typing(&mut p, "97");
        p.key(VK_RETURN);
        assert_eq!(p.values[room].as_deref(), Some("97"));
        p.key(VK_RIGHT);
        assert_eq!(p.values[room], None);
        assert!(store::value(&store::read(&file), "VICTORY_TEXTURE_ROOM_PERCENT").is_none());
        // A choice: round through STANDARD.
        let levels = at("VICTORY_LEVELS_ON_DEMAND");
        p.expert.as_mut().unwrap().at = levels;
        for want in [Some("0"), Some("1"), Some("auto"), None] {
            p.key(VK_RETURN);
            assert_eq!(p.values[levels].as_deref(), want);
        }
        p.key(VK_LEFT);
        assert_eq!(p.values[levels].as_deref(), Some("auto"));
        // ALL TO STANDARD, and back.
        p.expert.as_mut().unwrap().at = SETTINGS.len();
        p.key(VK_RETURN);
        assert!(p.values.iter().all(Option::is_none));
        p.key(VK_ESCAPE);
        assert!(p.expert.is_none());
    }

    /// Every row of both pages, in both languages: in the table, drawn, and the notes whole.
    #[test]
    fn every_row_has_both_languages_and_fits() {
        let mut keys: Vec<&str> = super::super::i18n::keys().chain(super::super::x3d::WORDS.iter().map(|(en, _)| *en)).collect();
        for (en, de) in WORDS.iter().chain(ABOUT) {
            assert!(!keys.contains(en), "twice: {en}");
            keys.push(en);
            assert_eq!(en.matches("{}").count(), de.matches("{}").count(), "{en}");
        }
        let check = |lines: &[String]| {
            assert_eq!(lines.len() + 1, super::super::TALL as usize);
            for l in lines {
                assert!(l.chars().count() <= super::super::COLUMNS as usize, "{l}");
                assert!(l.chars().all(|c| c == ' ' || super::super::letter(c) != super::super::glyph(b'#')), "{l}");
            }
        };
        let _ = super::super::i18n::missed();
        let dir = tempfile::tempdir().unwrap();
        for detected in [rtx_4060(), None] {
            let mut p = Page::of(Some(dir.path().join("s.txt")), detected);
            for lang in [Lang::En, Lang::De] {
                for nvidia in [true, false] {
                    p.nvidia = nvidia;
                    for at in 0..p.rows() {
                        p.at = at;
                        for note in ["", "PRESET 8 GB SET. APPLIES AT THE NEXT START", "STANDARD SET: NOTHING CHANGES. NEXT START", "NO CARD DETECTED", "COULD NOT SAVE THE SETTINGS FILE"] {
                            check(&p.lines(lang, note));
                        }
                        // The area whole: nothing past its last line.
                        let area = p.area(lang);
                        assert!(area.len() <= pages::AREA, "{at}: {}", area.len());
                    }
                }
                p.expert = Some(Expert { at: 0, input: None });
                for at in 0..SETTINGS.len() + 2 {
                    p.expert.as_mut().unwrap().at = at;
                    let values: Vec<Option<String>> = match SETTINGS.get(at).map(|s| s.kind) {
                        Some(Kind::Choice(v)) => std::iter::once(None).chain(v.iter().map(|(c, _)| Some((*c).to_owned()))).collect(),
                        Some(Kind::Number { min, max, .. }) => vec![None, Some(min.to_string()), Some(max.to_string())],
                        None => vec![None],
                    };
                    for v in values {
                        if at < SETTINGS.len() {
                            p.values[at] = v;
                        }
                        // The value whole, its bracket closed, in the row picked.
                        if at < SETTINGS.len() {
                            p.expert.as_mut().unwrap().input = None;
                            let e = p.expert.as_ref().unwrap();
                            assert!(p.expert_row(lang, at, e).ends_with(']'), "{}", p.expert_row(lang, at, e));
                        }
                        for input in [None, Some("123".to_owned())] {
                            p.expert.as_mut().unwrap().input = input;
                            for note in ["", "SAVED. APPLIES AT THE NEXT START", "ONLY 2048 TO 65536", "WHOLE NUMBER, NO POINT", "TOO LONG", "TYPE A VALUE, ENTER SETS IT, ESC CANCELS"] {
                                check(&p.lines(lang, note));
                            }
                        }
                        let e = p.expert.take().unwrap();
                        let area = p.expert_area(lang, &e);
                        assert!(area.len() <= pages::AREA, "{at} {lang:?}: {} lines", area.len());
                        p.expert = Some(e);
                    }
                    if at < SETTINGS.len() {
                        p.values[at] = None;
                    }
                }
                p.expert = None;
            }
        }
        for l in ABOUT_ITEM {
            assert!(l.chars().count() <= super::super::COLUMNS as usize);
        }
        let missed = super::super::i18n::missed();
        assert!(missed.is_empty(), "not in German: {missed:?}");
        // The labels fit their column with the longest value.
        for s in SETTINGS {
            for lang in [Lang::En, Lang::De] {
                assert!(tr(lang, s.label).chars().count() <= 31, "{}", s.label);
            }
        }
    }

    /// A card reports less than it is sold with: its size is the next whole GB, not the nearest.
    #[test]
    fn a_card_that_reports_less_than_its_size_gets_its_own_preset() {
        const MB: u64 = 1 << 20;
        // An RTX 5090 as DXGI reports it (32,187 MB of 32,768).
        assert_eq!(card_gb(32_187 * MB), 32);
        assert_eq!(preset(card_gb(32_187 * MB)).gb, 32);
        // Whole sizes stay, and a little under one is that one.
        assert_eq!([8 * 1024, 8 * 1024 - 161, 24 * 1024 - 434, 11 * 1024 - 137].map(|mb| card_gb(mb * MB)), [8, 8, 24, 11]);
        assert_eq!(card_gb(u64::MAX), 255);
    }

    /// The card detected here, if any (a GPU-less runner has none).
    #[test]
    fn this_card_is_read() {
        if let Some(d) = detect() {
            println!("{} {} GB nvidia {} amd {}: preset {} GB", d.name, d.gb, d.nvidia, d.amd, preset(d.gb).gb);
        }
    }
}
