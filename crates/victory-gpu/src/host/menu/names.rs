//! SHOW MENU NAMES (F1, GAME SETTINGS, the line under UNLOCK HIDDEN SETTINGS): the F1 box
//! closes and a narrow list stands at the right edge of the picture instead, numbered, of the
//! rows UNLOCK HIDDEN SETTINGS shows in the game's own menu (`victory_hle::hiddenrows`), by its
//! page, in the language of the F1 menu. The game's menu stays shown and takes the keys as when
//! F1 is closed; F1 brings the box back (at this line) and the list goes.
//!
//! Why. The game has no text for the nine Camera rows on this console (reported in the game,
//! 2026-11-29: they show without a name), and the twelve Controller rows carry the labels of the
//! rows they are twins of (by their label hashes, `ROWS` there), so each of those names stands
//! in the page twice; this list says which is which.
//!
//! What is known, and how sure. The names of the Camera rows are VI-Patch's for the same label
//! hashes (PS5, the same version: field of view, in vehicles, auto level, head bob, ragdoll,
//! cover, vehicles, hood camera; the underwater row by its description), said here in our own
//! words. The Controller rows' own meaning is not in the image (the label hashes have no text
//! there and no string of it hashes to them, joaat, 2026-11-29): they are numbered, and the game
//! names them itself. One of them (11) has the setting hash of its twin, so it changes the
//! same value; the others have their own. The order is the one the rows' descriptors lie in
//! (`.data`, `0x146c57c24` .. `0x146c580d8`), which the rows' accessors and their vtables
//! (`.rdata` `0x146555508` ..) follow as well; that the page lists them so, and where between
//! the shown rows, is not found in the image (the page is put together through callbacks,
//! `0x14239d470`): the list says so instead of a place.
//!
//! The list is drawn like the box, by copies onto the back buffer (`menu::Menu::draw`): each
//! line only as wide as its text, blank lines not at all, so as little of the game's picture is
//! covered as can be; a copy cannot blend, so the letters stand on black, not see-through.
//! shortcut: see-through would need a pass of its own with a blend state in the present path.

use super::i18n::{Lang, tr};

/// The widest a line of the list may be (it is cut there): narrow, beside the game's menu.
pub(super) const COLUMNS: usize = 36;
/// Its distance from the picture's right and top edges, in pixels.
pub(super) const MARGIN: u32 = 20;

/// Said instead of the list while UNLOCK HIDDEN SETTINGS is off: the rows are not in the game's
/// menu then, and a list of them would name what is not there.
pub(super) const OFF: &str = "TURN ON UNLOCK HIDDEN SETTINGS FIRST (THE LINE ABOVE)";
/// Said instead while it is on but the rows were not found (NOT ACTIVE): the same.
pub(super) const NOT_ACTIVE: &str = "NOT ACTIVE: THE GAME'S MENU SHOWS NO HIDDEN ROWS";

const TITLE: &str = "HIDDEN ROWS OF THE GAME'S MENU";
const BACK: &str = "F1: BACK TO THE F1 MENU";
const CAMERA: &str = "CAMERA > FIRST PERSON";
/// The Camera rows, in the order of `hiddenrows::ROWS`.
const CAMERA_ROWS: [&str; 9] = [
    "FIELD OF VIEW ON FOOT",
    "FIELD OF VIEW IN VEHICLES",
    "CAMERA AUTO LEVEL",
    "HEAD BOB",
    "FIRST PERSON WHEN KNOCKED DOWN",
    "FIRST PERSON IN COVER",
    "FIRST PERSON IN VEHICLES",
    "HOOD CAMERA IN VEHICLES",
    "FIRST PERSON UNDERWATER",
];
const CONTROLLER: &str = "CONTROLLER > FIRST PERSON AIM";
/// The Controller rows: numbered, the game names them (see the module).
const CONTROLLER_ROW: &str = "FIRST PERSON AIM/LOOK {}";
const CONTROLLER_ROWS: usize = 12;
/// The Controller row (of the twelve, from 0) with its twin's setting: the same value.
const SAME_VALUE: usize = 1;
/// The order was checked in the game's menu on 2026-11-29: the rows stand there as listed.
const FOOT: [&str; 2] = ["ORDER AS IN THE GAME'S MENU", "* CHANGES THE THIRD PERSON ONE TOO"];
/// The way into first person the game has no switch for (a known glitch, reported for the
/// Xbox and PS5 builds of 1.0.2.x): the camera rows above act there only. Steps as players
/// describe them (LibertyCity, GTABoom, PC Gamer, 2026-11); back to third person only by
/// loading a save. Numbered `1.` so that no step reads as one of the rows (` 1 `).
const GLITCH: [&str; 5] = [
    "FIRST PERSON (GLITCH, CONTROLLER):",
    "1. CONTROLLER: VIEW BUTTON=CAMERA",
    "2. SIT IN A CAR, DRIVER'S SEAT",
    "3. PHONE OUT, B AWAY, SPAM VIEW",
    "4. REPEAT; BACK: LOAD A SAVE",
];

/// The list's lines in `lang` (none wider than [`COLUMNS`]: the tests hold them to it).
pub(super) fn lines(lang: Lang) -> Vec<String> {
    let mut out = vec![tr(lang, TITLE), tr(lang, BACK), String::new(), tr(lang, CAMERA)];
    out.extend(CAMERA_ROWS.iter().enumerate().map(|(i, name)| format!("{:>2} {}", i + 1, tr(lang, name))));
    out.push(String::new());
    out.push(tr(lang, CONTROLLER));
    for i in 0..CONTROLLER_ROWS {
        let mark = if i == SAME_VALUE { " *" } else { "" };
        let name = tr(lang, &CONTROLLER_ROW.replace("{}", &(i + 1).to_string()));
        out.push(format!("{:>2} {name}{mark}", CAMERA_ROWS.len() + i + 1));
    }
    out.push(String::new());
    out.extend(FOOT.iter().map(|l| tr(lang, l)));
    out.push(String::new());
    out.extend(GLITCH.iter().map(|l| tr(lang, l)));
    // Cut there all the same (the tests hold every line to it, so nothing is lost).
    out.into_iter().map(|l| l.chars().take(COLUMNS).collect()).collect()
}

/// Where line `i` of the list (`chars` long; none for a blank one) is taken from the box's
/// picture (`menu::painted`, `scale` times the font's cells) and put on a picture of `width` by
/// `height`: the place `x`, `y`, the picture's rows from `top`, and the size, cut to the
/// picture. Every line starts at one `x`, so the list's left edge is straight, the widest line
/// [`MARGIN`] from the right edge, the first [`MARGIN`] from the top.
pub(super) fn line_box((width, height): (u32, u32), scale: u32, widest: usize, i: usize, chars: usize) -> Option<[u32; 5]> {
    let (cell, rim) = (super::CELL, super::RIM);
    let wide = |n: usize| (n as u32 * cell.0 + 2 * rim) * scale;
    let left = width.saturating_sub(wide(widest) + MARGIN);
    // The first line with the rim above it; each line its cell's rows.
    let top = if i == 0 { 0 } else { (rim + i as u32 * cell.1) * scale };
    let bottom = (rim + (i as u32 + 1) * cell.1) * scale;
    let y = MARGIN + top;
    if chars == 0 || y >= height || left >= width {
        return None;
    }
    Some([left, y, top, wide(chars).min(width - left), (bottom - top).min(height - y)])
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 21 rows, numbered 1 to 21 in two groups (9 and 12), each line within the list's width,
    /// in both languages; the box at the right edge of any picture, whatever its size.
    #[test]
    fn the_list_has_the_21_rows_and_stands_at_the_right_edge() {
        for lang in [Lang::En, Lang::De] {
            let lines = lines(lang);
            assert!(lines.len() <= super::super::TALL as usize, "{}", lines.len());
            for n in 1..=21 {
                assert_eq!(lines.iter().filter(|l| l.starts_with(&format!("{n:>2} "))).count(), 1, "{n} in {lines:?}");
            }
            assert!(lines.iter().all(|l| l.chars().count() <= COLUMNS), "{lines:?}");
        }
        let en = lines(Lang::En);
        assert_eq!(en[4], " 1 FIELD OF VIEW ON FOOT");
        assert_eq!(en.iter().position(|l| l.starts_with("10 ")).map(|i| en[i].as_str()), Some("10 FIRST PERSON AIM/LOOK 1"));
        assert!(en.iter().any(|l| l == "11 FIRST PERSON AIM/LOOK 2 *"));
        let de = lines(Lang::De);
        assert_eq!(de[4], " 1 SICHTFELD ZU FUSS");
        for (width, height) in [(1920, 1080), (2560, 1440), (3840, 2160), (1280, 720)] {
            let scale = (height / 540).max(1);
            let widest = en.iter().map(|l| l.chars().count()).max().unwrap();
            let [x, y, top, w, h] = line_box((width, height), scale, widest, 0, widest).unwrap();
            assert_eq!(x + w, width - MARGIN, "{width}x{height}");
            assert_eq!((y, top), (MARGIN, 0));
            // Narrow: under a third of the picture, the middle and left free.
            assert!(w * 3 < width && x > width / 2, "{width}x{height}: {w}");
            // The lines below it, one under another, starting at the same x, none blank drawn.
            let [x1, y1, top1, w1, h1] = line_box((width, height), scale, widest, 1, 3).unwrap();
            assert_eq!((x1, y1, top1), (x, y + h, h));
            assert!(w1 < w && h1 == super::super::CELL.1 * scale);
            assert!(line_box((width, height), scale, widest, 2, 0).is_none());
            let [_, y, _, _, h] = line_box((width, height), scale, widest, en.len() - 1, 5).unwrap();
            assert!(y + h <= height);
        }
    }

    /// On a picture of any size, one narrower or lower than the list too, every line's box lies
    /// inside the picture and inside the box's own picture it is copied from (`menu::Buffers`,
    /// `TALL` lines), and is never empty: a copy past either is not a valid one. 640 by 360 still
    /// has the whole list, [`MARGIN`] from the right edge.
    #[test]
    fn no_line_is_drawn_outside_the_picture_or_the_boxs_own() {
        for lang in [Lang::En, Lang::De] {
            let widths: Vec<usize> = lines(lang).iter().map(|l| l.chars().count()).collect();
            let widest = widths.iter().copied().max().unwrap();
            let shown = widths.iter().filter(|n| **n > 0).count();
            let sizes = [(0, 0), (1, 1), (20, 20), (21, 21), (100, 50), (224, 330), (243, 329), (244, 331), (320, 180), (640, 360), (960, 540), (600, 2160), (3840, 100), (1280, 720), (5120, 1440), (7680, 4320)];
            for (width, height) in sizes {
                let scale = (height / 540).max(1);
                let (from_w, from_h) = super::super::size(scale, super::super::TALL);
                let boxes: Vec<[u32; 5]> = widths.iter().enumerate().filter_map(|(i, &n)| line_box((width, height), scale, widest, i, n)).collect();
                for [x, y, top, w, h] in boxes.iter().copied() {
                    assert!(w > 0 && h > 0, "{width}x{height}: an empty box");
                    assert!(x + w <= width && y + h <= height, "{width}x{height}: {x}+{w}, {y}+{h}");
                    assert!(w <= from_w && top + h <= from_h, "{width}x{height}: {w} of {from_w}, {top}+{h} of {from_h}");
                }
                if (width, height) == (640, 360) {
                    assert_eq!(boxes.len(), shown, "the whole list");
                    assert_eq!(boxes.iter().map(|[x, _, _, w, _]| x + w).max(), Some(width - MARGIN));
                }
                if height <= MARGIN {
                    assert!(boxes.is_empty(), "{width}x{height}");
                }
            }
        }
    }
}
