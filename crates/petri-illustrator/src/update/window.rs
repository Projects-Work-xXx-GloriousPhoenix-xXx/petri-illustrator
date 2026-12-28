//! The arrow in the corner that says there is a newer version, and its window.

use std::sync::atomic::Ordering;
use std::time::Duration;

use eframe::egui::{self, RichText, Stroke, Vec2};

use super::{PAGE, Step, Updates};
use crate::app::{App, Pending};
use crate::i18n::{problem, tr, trf};

const WIDTH: f32 = 360.0;

/// What the user chose in the window.
enum Choice {
    Install,
    Restart,
    Look,
}

impl App {
    /// At the right end of the menu bar, once there is a newer version: an arrow and its number.
    pub(crate) fn update_button(&mut self, ui: &mut egui::Ui) {
        self.updates.receive();
        if !self.closes() {
            // The user did not close it after all.
            self.updates.restarting = false;
        }
        let Some(release) = &self.updates.release else {
            return;
        };
        let version = release.version().to_owned();
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            let accent = ui.visuals().selection.stroke.color;
            let text = RichText::new(&version).color(accent);
            let icon = egui::IdSalt::new("update-arrow");
            let arrow = egui::Atom::custom(icon, Vec2::splat(12.0));
            let response = egui::Button::new((arrow, text))
                .fill(ui.visuals().selection.bg_fill)
                .atom_ui(ui);
            if let Some(rect) = response.rect(icon) {
                let stroke = Stroke::new(1.6, accent);
                let (x, y) = (rect.center().x, rect.center().y);
                let at = |dx: f32, dy: f32| egui::pos2(x + dx, y + dy);
                let painter = ui.painter();
                painter.line_segment([at(0.0, -5.5), at(0.0, 2.0)], stroke);
                painter.line(vec![at(-3.5, -1.5), at(0.0, 2.0), at(3.5, -1.5)], stroke);
                painter.line_segment([at(-5.0, 5.5), at(5.0, 5.5)], stroke);
            }
            let hint = trf!("Version {version} is out: click to update", version);
            if response.response.on_hover_text(hint).clicked() {
                self.updates.open = true;
            }
        });
    }

    /// In the *Help* menu.
    pub(crate) fn update_menu(&mut self, ui: &mut egui::Ui) {
        if ui.button(tr("Check for updates")).clicked() {
            self.updates.look(ui.ctx(), true);
            ui.close();
        }
        ui.checkbox(
            &mut self.updates.at_start,
            tr("Check for updates at start"),
        )
        .on_hover_text(tr(
            "Asks GitHub for the number of the latest version; nothing about you or your nets is sent",
        ));
    }

    pub(crate) fn update_window(&mut self, ctx: &egui::Context) {
        if !self.updates.open {
            return;
        }
        let mut choice = None;
        let mut close = false;
        let frame = egui::Frame::popup(&ctx.global_style())
            .inner_margin(20)
            .corner_radius(12);
        let modal = egui::Modal::new(egui::Id::unique("update"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                self.updates.show(ui, &mut choice);
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    self.updates.choices(ui, &mut choice);
                    close = ui.button(tr("Close")).clicked();
                });
            });
        match choice {
            Some(Choice::Install) => self.updates.install(ctx),
            Some(Choice::Look) => self.updates.look(ctx, true),
            Some(Choice::Restart) => {
                close = true;
                self.updates.restarting = true;
                self.request(ctx, Pending::Quit);
            }
            None => {}
        }
        if close || modal.should_close() {
            self.updates.open = false;
        }
    }
}

impl Updates {
    fn show(&self, ui: &mut egui::Ui, choice: &mut Option<Choice>) {
        let own = env!("CARGO_PKG_VERSION");
        let version = self.release.as_ref().map_or(own, |r| r.version());
        match &self.step {
            Step::None | Step::Asking => {
                ui.horizontal(|ui| {
                    ui.spinner();
                    ui.label(tr("Looking for a new version"));
                });
                return;
            }
            Step::Latest => {
                ui.heading(tr("You have the latest version"));
                ui.label(RichText::new(own).weak());
                return;
            }
            Step::Silent(e) => {
                ui.heading(tr("Could not ask for the latest version"));
                ui.label(RichText::new(problem(e)).weak());
                if ui.button(tr("Try again")).clicked() {
                    *choice = Some(Choice::Look);
                }
                return;
            }
            _ => {}
        }
        ui.heading(trf!("Version {version}", version));
        ui.label(RichText::new(trf!("You have {own}", own)).weak());
        ui.hyperlink_to(tr("What is new"), PAGE);
        ui.add_space(6.0);
        match &self.step {
            Step::Loading(here) => {
                let whole = (self.release.as_ref())
                    .and_then(|r| r.package())
                    .map_or(1, |a| a.size.max(1));
                let part = here.load(Ordering::Relaxed) as f32 / whole as f32;
                ui.add(egui::ProgressBar::new(part.min(1.0)).show_percentage());
                ui.ctx().request_repaint_after(Duration::from_millis(100));
            }
            Step::Ready(_) => {
                ui.label(tr(
                    "It is in place and starts the next time you open the program.",
                ));
            }
            Step::Failed(e) => {
                ui.label(tr("Could not update. Your version is still in place."));
                ui.label(RichText::new(problem(e)).weak());
            }
            _ if (self.release.as_ref()).is_none_or(|r| r.package().is_none()) => {
                ui.label(tr(
                    "Download it from its page and put it in the place of this one.",
                ));
            }
            _ => {
                ui.label(tr(
                    "It takes the place of this program file; your nets and settings stay.",
                ));
            }
        }
    }

    fn choices(&self, ui: &mut egui::Ui, choice: &mut Option<Choice>) {
        let Some(release) = &self.release else {
            return;
        };
        let main = |ui: &mut egui::Ui, text: &str| {
            let fill = ui.visuals().selection.bg_fill;
            ui.add(egui::Button::new(text).fill(fill)).clicked()
        };
        match self.step {
            Step::Found if release.package().is_some() => {
                if main(ui, tr("Update")) {
                    *choice = Some(Choice::Install);
                }
            }
            Step::Ready(_) => {
                if main(ui, tr("Restart now")) {
                    *choice = Some(Choice::Restart);
                }
            }
            Step::Found | Step::Failed(_) => {
                if main(ui, tr("Open the page")) {
                    ui.ctx().open_url(egui::OpenUrl::new_tab(PAGE));
                }
            }
            _ => {}
        }
    }
}
