//! A crossing of two lines chosen on the canvas: its own style, and which of its lines is over
//! the other.

use crate::app::{App, Mode};
use crate::diagram;
use crate::i18n::{tr, trf};
use crate::links::{self, Crossing, crossing_hint, crossing_name};
use crate::properties_ui;
use eframe::egui::{self, Pos2};
use petri_core::{CrossingStyle, LineId, Net};

/// Crossings this near to each other are one point to the eye.
const SAME_POINT: f32 = 1.0;

/// A crossing by its two lines and its number among the crossings of the two.
pub(crate) type CrossingKey = ([LineId; 2], u32);

/// The crossing within `tolerance` of `p`, the nearest one.
pub(crate) fn crossing_at<'a>(
    all: impl IntoIterator<Item = &'a Crossing>,
    p: Pos2,
    tolerance: f32,
) -> Option<&'a Crossing> {
    (all.into_iter())
        .filter(|c| c.at.distance(p) <= tolerance)
        .min_by(|a, b| a.at.distance(p).total_cmp(&b.at.distance(p)))
}

/// What a line is called: an arc by its ends, a link by its places.
fn line_name(net: &Net, line: LineId) -> String {
    match line {
        LineId::Arc {
            place,
            transition,
            direction,
        } => {
            let place = net.place_name(place).to_owned();
            let transition = (net.transitions.get(transition.0 as usize))
                .map_or_else(String::new, |t| t.name.clone());
            match direction {
                petri_core::Direction::Input => format!("{place} → {transition}"),
                petri_core::Direction::Output => format!("{transition} → {place}"),
            }
        }
        LineId::Link(p) => trf!("link {name}", name = net.place_name(p)),
    }
}

impl App {
    /// The crossing chosen, while nothing else is selected.
    pub(crate) fn selected_crossing(&self) -> Option<CrossingKey> {
        (self.crossing).filter(|_| self.selection.is_empty() && self.mode == Mode::Edit)
    }

    /// The crossings shown now.
    pub(crate) fn crossings_shown(&self) -> Vec<Crossing> {
        links::crossings_of(&self.net, |l| self.link_shown(l, None), self.crossings)
    }

    /// All that cross where the crossing selected is: lines on their way to one node may share a
    /// point, and what is chosen there is for all of them.
    fn crossings_selected(&self) -> Vec<Crossing> {
        let Some(key) = self.selected_crossing() else {
            return Vec::new();
        };
        let mut shown = self.crossings_shown();
        let Some(at) = (shown.iter().find(|c| (c.ids, c.nth) == key)).map(|c| c.at) else {
            return Vec::new();
        };
        shown.retain(|c| c.at.distance(at) <= SAME_POINT);
        shown
    }

    /// The choices of the crossing selected. Returns whether there is one.
    pub(crate) fn crossing_panel(&mut self, ui: &mut egui::Ui) -> bool {
        let spot = self.crossings_selected();
        if spot.is_empty() {
            self.crossing = None;
            return false;
        }
        let mut lines: Vec<usize> = spot.iter().flat_map(|c| c.lines).collect();
        lines.sort_unstable();
        lines.dedup();
        let count = trf!("Of {n} lines", n = lines.len());
        properties_ui::header(ui, tr("Crossing"), &count, properties_ui::paint_net);
        properties_ui::title(ui, tr("How it is drawn"));
        self.crossing_styles(ui, &spot);
        // Links lie over all arcs.
        if lines.iter().all(|&i| i < self.net.arcs.len()) {
            properties_ui::title(ui, tr("Drawn over"));
            self.upper_line(ui, &lines);
        }
        true
    }

    /// The menu of the crossing selected. Returns whether there is one.
    pub(crate) fn crossing_menu(&mut self, ui: &mut egui::Ui) -> bool {
        let spot = self.crossings_selected();
        if !spot.is_empty() && self.crossing_styles(ui, &spot) {
            ui.close();
        }
        !spot.is_empty()
    }

    /// The styles to choose from for the crossings of one point. Returns whether one was chosen.
    fn crossing_styles(&mut self, ui: &mut egui::Ui, spot: &[Crossing]) -> bool {
        let Some(first) = spot.first() else {
            return false;
        };
        // None is marked where they differ.
        let own = self.net.crossing(first.ids, first.nth);
        let alike = (spot.iter()).all(|c| self.net.crossing(c.ids, c.nth) == own);
        let own = alike.then_some(own);
        let usual = crate::templates::crossing_style(&self.net, first.ids, first.nth);
        let usual = crossing_name(usual.unwrap_or(self.crossings));
        let mut chosen = own;
        ui.radio_value(
            &mut chosen,
            Some(None),
            trf!("As the others ({name})", name = usual),
        )
        .on_hover_text(tr("As chosen for all crossings in the menu View"));
        for style in CrossingStyle::ALL {
            ui.radio_value(&mut chosen, Some(Some(style)), crossing_name(style))
                .on_hover_text(crossing_hint(style));
        }
        let Some(style) = chosen.filter(|_| chosen != own) else {
            return false;
        };
        for c in spot {
            self.net.set_crossing(c.ids, c.nth, style);
        }
        true
    }

    /// Which of the arcs `lines` is drawn over the others.
    fn upper_line(&mut self, ui: &mut egui::Ui, lines: &[usize]) {
        let layer = |i: usize| (self.net.arcs[i].order, i);
        let top = lines.iter().copied().max_by_key(|&i| layer(i));
        let mut chosen = top;
        for &i in lines {
            let name = line_name(&self.net, (&self.net.arcs[i]).into());
            ui.add_enabled_ui(self.may_color(i), |ui| {
                ui.radio_value(&mut chosen, Some(i), name);
            });
        }
        if let (Some(chosen), Some(top)) = (chosen, top)
            && chosen != top
        {
            self.net.arcs[chosen].order = self.net.arcs[top].order.saturating_add(1);
        }
    }

    /// Selects the crossing at `p`, if there is one with no node on it.
    pub(crate) fn pick_crossing(&mut self, p: Pos2, tolerance: f32) -> bool {
        self.crossing = None;
        if diagram::node_at(&self.net, p, tolerance).is_some() {
            return false;
        }
        let shown = self.crossings_shown();
        self.crossing = crossing_at(&shown, p, tolerance).map(|c| (c.ids, c.nth));
        if self.crossing.is_some() {
            self.selection.clear();
        }
        self.crossing.is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{add_place, add_transition, connect, set_bends};

    #[test]
    fn a_style_is_chosen_for_all_the_lines_of_a_point() {
        let mut app = App::default();
        for (from, to) in [
            ((0.0, 0.0), (200.0, 200.0)),
            ((0.0, 200.0), (200.0, 0.0)),
            ((100.0, -100.0), (100.0, 300.0)),
        ] {
            let p = add_place(&mut app.net, from.into());
            let t = add_transition(&mut app.net, to.into());
            connect(&mut app.net, p, t, "standard");
            // Through the middle whatever the shapes at the ends are.
            let last = app.net.arcs.len() - 1;
            set_bends(&mut app.net, last, &[Pos2::new(99.0, 100.0)]);
        }
        assert!(app.pick_crossing(Pos2::new(99.0, 100.0), 6.0));
        let spot = app.crossings_selected();
        assert!(spot.len() >= 3, "{spot:?}");
        for c in &spot {
            app.net
                .set_crossing(c.ids, c.nth, Some(CrossingStyle::Plain));
        }
        let shown = app.crossings_shown();
        assert!(shown.iter().all(|c| c.style == CrossingStyle::Plain));
        assert!(!app.pick_crossing(Pos2::new(0.0, 0.0), 6.0));
        assert!(app.crossings_selected().is_empty());
    }
}
