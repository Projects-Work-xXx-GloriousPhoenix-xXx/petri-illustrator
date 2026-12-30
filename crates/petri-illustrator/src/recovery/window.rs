//! The question what to do with nets a program ended without saving.

use std::time::{Duration, SystemTime};

use eframe::egui::{self, Key, RichText, Vec2};

use crate::app::App;
use crate::i18n::{tr, trf};

const WIDTH: f32 = 440.0;

/// How long ago `when` was, in words.
pub(crate) fn ago(when: SystemTime) -> String {
    let minutes = when.elapsed().unwrap_or(Duration::ZERO).as_secs() / 60;
    match minutes {
        0..60 => trf!("{n} min ago", n = minutes.max(1)),
        60..1440 => trf!("{n} h ago", n = minutes / 60),
        _ => trf!("{n} d ago", n = minutes / 1440),
    }
}

impl App {
    pub(crate) fn recovery_window(&mut self, ctx: &egui::Context) {
        if self.recovery.found.is_empty() {
            return;
        }
        let (mut restore, mut discard, mut later) = (None, None, false);
        let frame = egui::Frame::popup(&ctx.global_style())
            .inner_margin(20)
            .corner_radius(12);
        egui::Modal::new(egui::Id::unique("recovery"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                ui.label(RichText::new(tr("Unsaved nets")).size(18.0).strong());
                ui.add_space(8.0);
                ui.label(tr("The program ended before these were saved:"));
                ui.add_space(8.0);
                egui::ScrollArea::vertical()
                    .max_height(300.0)
                    .show(ui, |ui| {
                        for (i, found) in self.recovery.found.iter().enumerate() {
                            let row = Vec2::new(WIDTH, 44.0);
                            let layout = egui::Layout::right_to_left(egui::Align::Center);
                            ui.allocate_ui_with_layout(row, layout, |ui| {
                                if ui.button(tr("Delete")).clicked() {
                                    discard = Some(i);
                                }
                                if ui.button(tr("Restore")).clicked() {
                                    restore = Some(i);
                                }
                                let rest = egui::Layout::top_down(egui::Align::Min);
                                ui.with_layout(rest, |ui| {
                                    let name = match found.net.name.trim() {
                                        "" => tr("Untitled"),
                                        name => name,
                                    };
                                    ui.add(
                                        egui::Label::new(RichText::new(name).strong()).truncate(),
                                    );
                                    let file = (found.file.as_ref())
                                        .and_then(|f| f.file_name())
                                        .map(|f| format!("{}, ", f.to_string_lossy()));
                                    let about =
                                        format!("{}{}", file.unwrap_or_default(), ago(found.when));
                                    let about = RichText::new(about).weak().small();
                                    let label = ui.add(egui::Label::new(about).truncate());
                                    if let Some(file) = &found.file {
                                        label.on_hover_text(file.display().to_string());
                                    }
                                });
                            });
                        }
                    });
                ui.add_space(12.0);
                let row = Vec2::new(WIDTH, crate::new_ui::BUTTON);
                let layout = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, layout, |ui| {
                    let button =
                        egui::Button::new(tr("Not now")).min_size(crate::new_ui::BUTTON_SIZE);
                    later = ui
                        .add(button)
                        .on_hover_text(tr("Offer them again at the next start"))
                        .clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape));
                });
            });
        if let Some(i) = restore {
            self.restore(i);
        } else if let Some(i) = discard {
            self.discard(i);
        } else if later {
            self.recovery.found.clear();
        }
    }
}
