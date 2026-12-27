//! The switch of coloured tokens beside the home button: off, as at first, nothing in the window
//! is about colours.

use super::{READY, paint_dot};
use crate::app::{App, Mode};
use crate::i18n::tr;
use eframe::egui::{self, Align2, Color32, Key, Painter, Rect, RichText, Vec2};
use petri_core::Rgb;

const WIDTH: f32 = 420.0;

/// Three dots, one above two.
fn paint_dots(painter: &Painter, rect: Rect, ink: Color32, colours: [Option<Rgb>; 3]) {
    let side = rect.width();
    let places = [(0.0, -0.24), (-0.27, 0.22), (0.27, 0.22)];
    for ((x, y), colour) in places.into_iter().zip(colours) {
        let at = rect.center() + side * Vec2::new(x, y);
        paint_dot(painter, at, side * 0.21, colour, ink);
    }
}

fn paint_on(painter: &Painter, rect: Rect, ink: Color32) {
    paint_dots(painter, rect, ink, [0, 1, 2].map(|i| Some(READY[i].1)));
}

fn paint_off(painter: &Painter, rect: Rect, ink: Color32) {
    paint_dots(painter, rect, ink, [None; 3]);
}

impl App {
    /// Whether the window offers coloured tokens: they were switched on, or the net has them.
    pub(crate) fn colours_shown(&self) -> bool {
        self.colours_on || self.stash.as_ref().unwrap_or(&self.net).knows_colours()
    }

    /// The switch, to the left of `home` on `canvas`, where tokens are drawn; whether it changed
    /// something.
    pub(crate) fn colours_switch(&mut self, ui: &mut egui::Ui, canvas: Rect, home: Rect) -> bool {
        if self.mode != Mode::Edit || self.tab.is_some() || !self.shows_nodes() {
            return false;
        }
        let on = self.colours_shown();
        // Also after the last colour is removed from the list by hand.
        self.colours_on = on;
        let paint = if on { paint_on } else { paint_off };
        let button = crate::tools_ui::floating(
            ui,
            canvas.with_max_x(home.left()),
            Align2::RIGHT_TOP,
            "",
            paint,
        )
        .on_hover_text(if on {
            tr("Coloured tokens are on: click to do without them")
        } else {
            tr("Coloured tokens: kinds of tokens the net tells apart. Click to turn them on")
        });
        if button.clicked() {
            if !on {
                self.colours_on = true;
                // To show the list of the colours, in the panel of the net.
                self.selection.clear();
            } else if self.net.knows_colours() {
                self.colours_off_asked = true;
            } else {
                self.colours_on = false;
            }
        }
        button.clicked()
    }

    /// The question before the colours of a net are given up.
    pub(crate) fn colours_off_window(&mut self, ctx: &egui::Context) {
        if !self.colours_off_asked {
            return;
        }
        let mut choice = None;
        let frame = egui::Frame::popup(&ctx.global_style())
            .inner_margin(20)
            .corner_radius(12);
        egui::Modal::new(egui::Id::unique("colours-off"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                let title = tr("Turn coloured tokens off?");
                ui.label(RichText::new(title).size(18.0).strong());
                ui.add_space(8.0);
                ui.label(tr(
                    "All tokens of the net become plain black ones, as many as there are now, and \
                     the arcs take and put as many plain ones. The list of the colours and the \
                     delays and priorities set by colour are removed.",
                ));
                ui.add_space(4.0);
                let warning = tr("Turning them on again does not bring the colours back.");
                ui.label(RichText::new(warning).strong());
                ui.add_space(16.0);
                let layout = egui::Layout::right_to_left(egui::Align::Center);
                let row = Vec2::new(WIDTH, crate::new_ui::BUTTON);
                ui.allocate_ui_with_layout(row, layout, |ui| {
                    if ui
                        .add(crate::new_ui::main_button(ui, tr("Cancel")))
                        .clicked()
                        || ui.input(|i| i.key_pressed(Key::Escape))
                    {
                        choice = Some(false);
                    }
                    let off =
                        egui::Button::new(tr("Turn off")).min_size(crate::new_ui::BUTTON_SIZE);
                    if ui
                        .add(off)
                        .on_hover_text(tr("Undo (Ctrl+Z) takes this step back"))
                        .clicked()
                    {
                        choice = Some(true);
                    }
                });
            });
        if let Some(off) = choice {
            self.colours_off_asked = false;
            if off {
                self.colours_off();
            }
        }
    }

    /// Makes all tokens plain, as one undo step, and hides what is about colours.
    pub(super) fn colours_off(&mut self) {
        self.commit_history();
        self.change_document(petri_core::Net::make_plain);
        self.commit_history();
        self.colours_on = false;
    }
}
