//! The Rust function that builds a Petri object with `petri-core`, and the window that shows it.
//!
//! The function of an object adds it to a net and takes the places it shares with others as
//! arguments; the function of the whole net returns the net. Drawing (positions, lines, folding)
//! is left out: it does not change what the net does.

mod colours;
mod names;
mod numbers;
mod writer;

#[cfg(test)]
mod tests;

use crate::app::App;
use crate::diagram::{Node, Selection};
use crate::i18n::{tr, trf};
use eframe::egui;
use petri_core::ObjectId;
use writer::object_id;

pub(crate) use writer::function;

/// The field `mean` with the value `mean`.
fn of(mean: &str) -> String {
    if mean == "mean" {
        mean.to_owned()
    } else {
        format!("mean: {mean}")
    }
}

/// What the window shows the code of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Shown {
    object: Option<ObjectId>,
}

impl App {
    /// Opens the window with the code of the object selected, or of the object of the nodes
    /// selected, or of the whole net.
    pub(crate) fn open_code(&mut self) {
        let net = &self.net;
        let mut objects = self.selection.iter().map(|s| match s {
            Selection::Object(o) => Some(*o),
            Selection::Node(Node::Place(p)) => net.places.get(p.0 as usize).and_then(|p| p.object),
            Selection::Node(Node::Transition(t)) => {
                net.transitions.get(t.0 as usize).and_then(|t| t.object)
            }
            Selection::Arc(_) | Selection::Link(_) => None,
        });
        let first = objects.next().flatten();
        let object = first.filter(|_| objects.all(|o| o == first));
        self.code = Some(Shown { object });
    }

    /// The window with the function of an object. It follows the net as it is changed.
    pub(crate) fn code_window(&mut self, ctx: &egui::Context) {
        let Some(mut shown) = self.code else {
            return;
        };
        let net = &self.net;
        let exists = |o: &ObjectId| (o.0 as usize) < net.objects.len();
        shown.object = shown.object.filter(exists);
        let code = function(net, shown.object);
        let whole = tr("The whole net");
        let mut open = true;
        let mut copied = false;
        egui::Window::new(tr("Code"))
            .open(&mut open)
            .collapsible(false)
            .default_size([680.0, 480.0])
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    if !net.objects.is_empty() {
                        ui.label(tr("Petri object"));
                        let label = |o: ObjectId| net.object_path(o);
                        crate::tools_ui::field(ui, |ui| {
                            crate::tools_ui::dropdown("code-object")
                                .selected_text(shown.object.map_or(whole.to_owned(), label))
                                .show_ui(ui, |ui| {
                                    ui.selectable_value(&mut shown.object, None, whole);
                                    for o in (0..net.objects.len()).map(object_id) {
                                        ui.selectable_value(&mut shown.object, Some(o), label(o));
                                    }
                                });
                        });
                    }
                    if ui.button(tr("Copy")).clicked() {
                        ui.ctx().copy_text(code.clone());
                        copied = true;
                    }
                });
                ui.weak(trf!(
                    "Rust, for {library}, the library of this program.",
                    library = "petri-core"
                ));
                ui.separator();
                egui::ScrollArea::both()
                    .auto_shrink([false, false])
                    .show(ui, |ui| {
                        let mut text = code.as_str();
                        ui.add(
                            egui::TextEdit::multiline(&mut text)
                                .code_editor()
                                .desired_width(f32::INFINITY)
                                .frame(egui::Frame::NONE),
                        );
                    });
            });
        self.code = open.then_some(shown);
        if copied {
            self.info(tr("The code is copied."));
        }
    }
}
