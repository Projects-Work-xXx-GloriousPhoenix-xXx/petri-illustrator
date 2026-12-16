//! Desktop editor and simulator for Petri nets.

// No console window behind the app in release builds on Windows.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use eframe::egui;
use petri_core::ArcKindRegistry;

// The app will use these as the editor and simulation views are built.
use petri_io as _;
use petri_sim as _;

fn main() -> eframe::Result {
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Petri Illustrator")
            .with_inner_size([1200.0, 800.0])
            .with_min_inner_size([640.0, 480.0]),
        ..Default::default()
    };
    eframe::run_native(
        "Petri Illustrator",
        options,
        Box::new(|_cc| Ok(Box::<App>::default())),
    )
}

#[derive(Debug)]
struct App {
    registry: ArcKindRegistry,
}

impl Default for App {
    fn default() -> Self {
        Self {
            registry: ArcKindRegistry::with_builtins(),
        }
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        egui::Panel::top("menu").show(ui, |ui| {
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button("File", |ui| {
                    if ui.button("Quit").clicked() {
                        ui.ctx().send_viewport_cmd(egui::ViewportCommand::Close);
                    }
                });
            });
        });

        egui::Panel::left("palette").resizable(true).show(ui, |ui| {
            ui.heading("Arc kinds");
            for id in self.registry.ids() {
                ui.label(id);
            }
        });

        egui::CentralPanel::default().show(ui, |ui| {
            ui.centered_and_justified(|ui| {
                ui.label("The net canvas will be here.");
            });
        });
    }
}
