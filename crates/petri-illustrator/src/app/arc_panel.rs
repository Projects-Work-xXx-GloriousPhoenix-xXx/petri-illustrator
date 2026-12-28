//! The part of an arc's panel about its line: its bends and its ends.

use super::App;
use crate::diagram;
use crate::diagram::Selection;
use crate::i18n::tr;
use eframe::egui;
use eframe::egui::RichText;

impl App {
    /// What to do with the line of arc `index`: how to bend it, and a button to straighten it.
    pub(crate) fn arc_line(&mut self, ui: &mut egui::Ui, index: usize) {
        let Some(arc) = self.net.arcs.get(index) else {
            return;
        };
        let bent = !diagram::bends(&self.net, arc).is_empty();
        self.bend_list(ui, Selection::Arc(index));
        ui.add_space(6.0);
        if ui
            .add_enabled(bent, egui::Button::new(tr("Straighten")))
            .on_hover_text(tr("Take out all bends"))
            .clicked()
        {
            diagram::set_bends(&mut self.net, index, &[]);
        }
        let chosen = !diagram::ends(&self.net, &self.net.arcs[index]).is_empty();
        if ui
            .add_enabled(chosen, egui::Button::new(tr("Automatic ends")))
            .on_hover_text(tr("Lets the program choose where the arc meets its nodes"))
            .clicked()
        {
            for target in [false, true] {
                diagram::set_end(&mut self.net, index, target, None, false);
            }
        }
        ui.label(
            RichText::new(tr(
                "Drag the arc to bend it; drag a bend to move it, click it to type its place, Del \
                 takes it out.",
            ))
            .weak(),
        );
        ui.label(
            RichText::new(tr(
                "Drag a round handle at an end of the arc along the edge of the node to choose \
                 where they meet; double-click it to leave that to the program.",
            ))
            .weak(),
        );
    }
}
