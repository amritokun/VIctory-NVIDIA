//! VIctory NVIDIA launcher: gets `victory.exe` (the newest release, or a build of the newest
//! `main`), keeps it up to date, and starts the game with settings picked for the PC, for
//! players who have never used git or a terminal. See `launcher/README.md`.

#![cfg_attr(windows, windows_subsystem = "windows")]

mod app;
mod art;
mod config;
mod game;
mod i18n;
mod icons;
mod install;
mod session;
mod system;
mod task;
mod theme;

use eframe::egui;

fn main() -> eframe::Result {
    let icon = crate::art::icon();
    let viewport = egui::ViewportBuilder::default()
        .with_title("VIctory NVIDIA")
        .with_inner_size([1100.0, 700.0])
        .with_min_inner_size([980.0, 640.0])
        .with_icon(egui::IconData {
            width: icon.width(),
            height: icon.height(),
            rgba: icon.into_raw(),
        });
    eframe::run_native(
        "VIctory NVIDIA",
        eframe::NativeOptions {
            viewport,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(app::App::new(cc)))),
    )
}
