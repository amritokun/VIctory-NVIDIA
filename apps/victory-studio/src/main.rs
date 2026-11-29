//! VIctory Studio on its own: the same app `victory studio` opens.
#![cfg_attr(windows, windows_subsystem = "windows")]

fn main() {
    if let Err(e) = victory_studio::run(std::env::args().skip(1).collect()) {
        eprintln!("{e}");
    }
}
