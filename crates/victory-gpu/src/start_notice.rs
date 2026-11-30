//! Lines the start adds to the notice at the top of the picture
//! (`host::panel::Notice`), above the warm-up and frame generation lines.

use std::sync::Mutex;

static LINES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());

/// Adds Fluent message IDs to the startup notice. Call before the title
/// makes its swap chain.
pub fn add(lines: &[&'static str]) {
    LINES.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(lines);
}

/// Translates the messages in the order they were added.
pub(crate) fn lines() -> Vec<String> {
    LINES.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|id| victory_i18n::tr!(*id)).collect()
}
