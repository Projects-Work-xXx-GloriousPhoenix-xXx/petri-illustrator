//! Desktop editor and simulator for Petri nets.

// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod canvas;
mod diagram;
mod geometry;
mod history;
mod labels;
mod numbers;
mod simulate;
mod speed;
mod templates;

use eframe::egui;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Petri Illustrator")
            .with_inner_size([1280.0, 800.0])
            .with_min_inner_size([720.0, 480.0])
            .with_maximized(true),
        // Always start maximized instead of restoring the last window size.
        persist_window: false,
        ..Default::default()
    };
    eframe::run_native(
        "Petri Illustrator",
        options,
        Box::new(|cc| {
            // The theme chosen last time, light on the first run.
            let theme = cc
                .storage
                .and_then(|s| eframe::get_value(s, app::THEME_KEY))
                .unwrap_or(egui::ThemePreference::Light);
            cc.egui_ctx.set_theme(theme);
            let recent = cc
                .storage
                .and_then(|s| eframe::get_value(s, app::RECENT_KEY))
                .unwrap_or_default();
            Ok(Box::new(app::App::new(theme, recent)))
        }),
    )
}
