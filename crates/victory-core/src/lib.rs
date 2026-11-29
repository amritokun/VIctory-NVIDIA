//! Shared plumbing for every VIctory crate and tool.
//!
//! * [`config`]: where the user's files live (never inside the repository).
//! * [`policy`]: the runtime half of rule #1, refusing to write
//!   game-derived data into the source tree.
//! * [`logging`]: one tracing setup for all binaries.
//! * [`pad`]: the keys of the keyboard's stand-in gamepad.

pub mod config;
pub mod logging;
pub mod pad;
pub mod policy;

pub use config::Config;
pub use policy::{PolicyError, ensure_outside_repo};
pub use victory_i18n as i18n;

/// Load the language for commands that do not already have the menu settings.
pub fn init_ui_language(explicit: Option<&str>, ignore_saved: bool) -> i18n::Locale {
    let saved = (!ignore_saved).then(saved_ui_language).flatten();
    i18n::init(explicit, saved.as_deref())
}

fn saved_ui_language() -> Option<String> {
    let settings = std::env::var_os("VICTORY_MENU_FILE").filter(|path| !path.is_empty()).map(std::path::PathBuf::from)
        .or_else(|| Some(config::home_override()
            .or_else(|| std::env::var_os("LOCALAPPDATA").map(|base| std::path::PathBuf::from(base).join("victory")))?
            .join("victory-settings.txt")))?;
    std::fs::read_to_string(settings).ok()?.lines().rev().filter_map(|line| line.split_once('='))
        .find_map(|(key, value)| (key.trim() == i18n::LANGUAGE_SETTING).then(|| value.trim().into()))
}
