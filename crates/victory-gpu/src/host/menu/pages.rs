//! The pages X3D OPTION ([`super::x3d`]) and VRAM PRESETS ([`super::vram`]) open from the main page,
//! and what they share: the box's layout (a shorter list than the main page's, so the description
//! area under it has room for a long note at all times, as on a BIOS page), the note a key leaves,
//! and the keys an input reads. The main page knows them only as [`Pages`].

use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DECIMAL, VK_OEM_COMMA, VK_OEM_MINUS, VK_OEM_PERIOD, VK_SUBTRACT};

use super::i18n::{Lang, tr};
use super::{COLUMNS, TALL, vram, x3d};

/// The rows of a page's list shown at once.
pub(super) const LIST_ROWS: usize = 10;
/// The lines of the description area: the rest of the tall box after the title, the keys, a blank,
/// the list, a blank, the note and the repository's line.
pub(super) const AREA: usize = TALL as usize - 3 - LIST_ROWS - 1 - 1 - 1;

/// What a key did on a page: the note to show (none: the page's own), and whether it is left.
pub(super) struct Done {
    pub(super) note: Option<String>,
    pub(super) back: bool,
}

impl Done {
    pub(super) fn say(note: impl Into<String>) -> Done {
        Done { note: Some(note.into()), back: false }
    }
    pub(super) fn quiet() -> Done {
        Done { note: None, back: false }
    }
    pub(super) fn back() -> Done {
        Done { note: None, back: true }
    }
}

/// The character a key types in an input: digits (both rows), minus, comma, point.
pub(super) fn typed(vk: u16) -> Option<char> {
    match vk {
        0x30..=0x39 => char::from_digit(u32::from(vk - 0x30), 10),
        0x60..=0x69 => char::from_digit(u32::from(vk - 0x60), 10),
        VK_OEM_MINUS | VK_SUBTRACT => Some('-'),
        VK_OEM_COMMA => Some(','),
        VK_OEM_PERIOD | VK_DECIMAL => Some('.'),
        _ => None,
    }
}

/// A line cut to the box.
pub(super) fn cut(line: &str) -> String {
    line.chars().take(COLUMNS as usize).collect()
}

/// Text the box's letters can draw: what they lack becomes `-`.
pub(super) fn drawable(text: &str) -> String {
    text.chars().map(|c| if c == ' ' || super::letter(c) != super::glyph(b'#') { c } else { '-' }).collect()
}

/// A page's lines (without the repository's, which the menu adds): its title and keys in `lang`, a
/// blank, `rows` around `at`, a blank, the description area (`area`, already in `lang`, cut or
/// filled to [`AREA`]) and the note (`note` in `lang`, else `idle`, already in `lang`).
#[allow(clippy::too_many_arguments)]
pub(super) fn layout(lang: Lang, title: &str, keys: &str, rows: &[String], at: usize, area: Vec<String>, note: &str, idle: &str) -> Vec<String> {
    let mut out = vec![cut(&tr(lang, title)), cut(&tr(lang, keys)), String::new()];
    out.extend(super::window(rows, at, LIST_ROWS));
    out.push(String::new());
    let mut area: Vec<String> = area.iter().map(|l| cut(l)).collect();
    area.resize(AREA, String::new());
    out.extend(area);
    out.push(cut(&if note.is_empty() { idle.to_owned() } else { tr(lang, note) }));
    out
}

/// The description area's text: `head` lines, then the note wrapped to the box.
pub(super) fn area(head: Vec<String>, note: &str) -> Vec<String> {
    let mut out = head;
    out.extend(super::help::wrap(note, COLUMNS as usize));
    out
}

enum Open {
    X3d(x3d::Page),
    Vram(vram::Page),
}

/// The page open from the main page, if any.
#[derive(Default)]
pub(super) struct Pages {
    open: Option<Open>,
}

impl Pages {
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    pub(super) fn open_x3d(&mut self) {
        self.open = Some(Open::X3d(x3d::Page::open(super::settings_file())));
    }

    pub(super) fn open_vram(&mut self) {
        self.open = Some(Open::Vram(vram::Page::open(super::settings_file())));
    }

    pub(super) fn close(&mut self) {
        self.open = None;
    }

    /// A key while a page is open; the page is closed when it says so.
    pub(super) fn key(&mut self, vk: u16) -> Done {
        let done = match self.open.as_mut() {
            Some(Open::X3d(p)) => p.key(vk),
            Some(Open::Vram(p)) => p.key(vk),
            None => Done::back(),
        };
        if done.back {
            self.open = None;
        }
        done
    }

    /// The open page's lines, without the repository's.
    pub(super) fn lines(&self, lang: Lang, note: &str) -> Option<Vec<String>> {
        match self.open.as_ref()? {
            Open::X3d(p) => Some(p.lines(lang, note)),
            Open::Vram(p) => Some(p.lines(lang, note)),
        }
    }
}
