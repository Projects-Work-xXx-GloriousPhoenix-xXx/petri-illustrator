//! Desktop editor and simulator for Petri nets.

// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod canvas;
mod diagram;
mod geometry;
mod history;
mod labels;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Petri Illustrator")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([720.0, 480.0])
            .with_maximized(true),
        ..Default::default()
    };
    eframe::run_native(
        "Petri Illustrator",
        options,
        Box::new(|cc| {
            // Light by default; a theme switch comes later.
            cc.egui_ctx.set_theme(egui::Theme::Light);
            Ok(Box::<app::App>::default())
        }),
    )
}
