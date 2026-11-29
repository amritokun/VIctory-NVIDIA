//! victory-probe: a test helper for runs that are compared against each other.
//!
//! It attaches to the running `victory*.exe`, finds the title's image in it,
//! and reads or writes words of the title's memory. Its main use is the world
//! clock: the time of day changes how much the card holds and draws, so runs
//! taken at different in-game hours are not comparable. `find clock` finds
//! the clock's two words on the user's machine; `hold HH:MM` (or the layer's
//! own `VICTORY_IMAGE_HOLD`, see `hold-args`) keeps them still.
//!
//! Nothing of the title is stored in this crate (docs/asset-policy.md): where
//! the words live is found on the user's machine and kept in the user's own
//! settings file, `%LOCALAPPDATA%\victory\probe\probe.cfg`.
//!
//! `victory-probe help` lists the commands; docs/victory-probe.md has the rest.

#[cfg(windows)]
mod imp;

#[cfg(windows)]
fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = imp::main(&args) {
        eprintln!("victory-probe: {e}");
        std::process::exit(1);
    }
}

#[cfg(not(windows))]
fn main() {
    eprintln!("victory-probe: Windows only (it reads the memory of a running victory.exe)");
    std::process::exit(1);
}
