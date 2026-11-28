//! Which console the title runs on. Titles pick settings (resolution,
//! memory budgets) by it, so the user chooses; Series X unless told.

use std::sync::atomic::{AtomicBool, Ordering};

const GIB: usize = 1 << 30;

/// Saved setting and menu label for each Series X output profile.
pub const SERIES_X_PICTURES: &[(&str, &str)] = &[
    ("1440", "2560X1440"),
    ("1080to1440", "1080P TO 1440P"),
    ("4k", "3840X2160"),
    ("2560x1080", "2560X1080"),
    ("3440x1440", "3440X1440"),
    ("3840x1600", "3840X1600"),
    ("5120x2160", "5120X2160"),
    ("3840x1080", "3840X1080"),
    ("5120x1440", "5120X1440"),
    ("7680x2160", "7680X2160"),
];

/// Only the wide presets use literal dimensions as their setting.
pub fn ultrawide_size(setting: &str) -> Option<[u32; 2]> {
    let (key, _) = SERIES_X_PICTURES.iter().find(|(key, _)| *key == setting)?;
    let (width, height) = key.split_once('x')?;
    Some([width.parse().ok()?, height.parse().ok()?])
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Console {
    #[default]
    SeriesX,
    SeriesS,
}

impl Console {
    /// Title memory in bytes: (GPU-optimal, standard). Series X in the
    /// advanced configuration; Series S has one range, counted as standard
    /// (7,776 MiB, the published console-mode figure).
    // shortcut: later system updates gave Series S titles more (amount not
    // published here); the title sizes nothing from this figure
    // (it goes by the device type), so update it if a title does.
    pub const fn title_memory(self) -> (usize, usize) {
        match self {
            Console::SeriesX => (10 * GIB, 7 * GIB / 2),
            Console::SeriesS => (0, 7_776 << 20),
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Console::SeriesX => "Xbox Series X",
            Console::SeriesS => "Xbox Series S",
        }
    }
}

static SERIES_S: AtomicBool = AtomicBool::new(false);

/// Set before the title starts.
pub fn set(console: Console) {
    SERIES_S.store(console == Console::SeriesS, Ordering::Relaxed);
}

pub fn current() -> Console {
    if SERIES_S.load(Ordering::Relaxed) {
        Console::SeriesS
    } else {
        Console::SeriesX
    }
}
