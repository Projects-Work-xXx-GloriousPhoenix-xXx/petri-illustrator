//! A crossing of two lines chosen on the canvas: its own style, and which of its lines is over
//! the other.

use crate::app::{App, Mode};
use crate::diagram::{self, Selection};
use crate::i18n::{tr, trf};
use crate::links::{self, Crossing, crossing_hint, crossing_name};
use crate::properties_ui;
use eframe::egui::{self, Pos2};
use petri_core::{CrossingStyle, LineId, Net};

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
pub(crate) fn line_name(net: &Net, line: LineId) -> String {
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

/// The size of the marks of crossings, to be slid. Returns whether it changed.
pub(crate) fn size_slider(ui: &mut egui::Ui, size: &mut f32) -> bool {
    ui.add(
        egui::Slider::new(size, links::MARK_SIZES)
            .step_by(1.0)
            .fixed_decimals(0),
    )
    .on_hover_text(tr("Of dots, hollow dots and crosses, across"))
    .changed()
}

impl App {
    /// The style and the size of the crossings that have none of their own.
    pub(crate) fn usual_crossings(&self) -> links::UsualCrossings {
        links::UsualCrossings {
            arcs: (self.crossings, self.crossing_size),
            links: (self.link_crossings, self.link_crossing_size),
        }
    }

    /// How all crossings are drawn: a column for those of arcs, one for those with links.
    pub(crate) fn crossing_choices(&mut self, ui: &mut egui::Ui) {
        egui::Grid::new("crossing-choices").show(ui, |ui| {
            ui.label("");
            ui.label(egui::RichText::new(tr("Arcs")).weak());
            ui.label(egui::RichText::new(tr("Links")).weak())
                .on_hover_text(tr(
                    "Where a dashed line between Petri objects crosses another or an arc",
                ));
            ui.end_row();
            for style in CrossingStyle::ALL {
                ui.label(crossing_name(style))
                    .on_hover_text(crossing_hint(style));
                for chosen in [&mut self.crossings, &mut self.link_crossings] {
                    ui.radio_value(chosen, style, "")
                        .on_hover_text(crossing_hint(style));
                }
                ui.end_row();
            }
            ui.label(tr("Size"));
            ui.spacing_mut().slider_width = 60.0;
            size_slider(ui, &mut self.crossing_size);
            size_slider(ui, &mut self.link_crossing_size);
            ui.end_row();
        });
    }

    /// The crossing chosen, while nothing else is selected.
    pub(crate) fn selected_crossing(&self) -> Option<CrossingKey> {
        (self.crossing).filter(|_| self.selection.is_empty() && self.mode == Mode::Edit)
    }

    /// The crossings shown now.
    pub(crate) fn crossings_shown(&self) -> Vec<Crossing> {
        let mut all = links::crossings_of(
            &self.net,
            |l| self.link_shown(l, None),
            self.usual_crossings(),
        );
        self.leave_seen(&mut all, &crate::diagram::arc_paths(&self.net));
        all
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
        shown.retain(|c| c.at.distance(at) <= links::SAME_POINT);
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
        if let Some(at) = spot.first().map(|c| c.at)
            && let Some(&(item, i)) = self.bends_at(at).first()
        {
            self.crossing_bend(ui, item, i);
        }
        properties_ui::title(ui, tr("How it is drawn"));
        self.crossing_styles(ui, &spot);
        self.crossing_size_field(ui, &spot);
        // Links lie over all arcs.
        if lines.iter().all(|&i| i < self.net.arcs.len()) {
            properties_ui::title(ui, tr("Drawn over"));
            self.upper_line(ui, &lines);
        }
        true
    }

    /// The bend that lines have where they cross: bend `i` of `item` and those with it.
    fn crossing_bend(&mut self, ui: &mut egui::Ui, item: Selection, i: usize) {
        let at = self.bends_of(item)[i];
        self.bend_position(ui, item, i, tr("Bend"));
        let now = self.bends_of(item).get(i).copied().unwrap_or(at);
        if now != at && self.selected_crossing().is_some() {
            // The crossing goes along; where there is none any more, the bend is selected.
            let shown = self.crossings_shown();
            self.crossing = crossing_at(&shown, now, links::SAME_POINT).map(|c| (c.ids, c.nth));
            if self.crossing.is_none() {
                self.selection = vec![item];
                self.select_bend(item, Some(i));
            }
        }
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
        let usual = self.usual_crossings();
        let (usual, _) = links::usual_crossing(&self.net, first.ids, first.nth, usual);
        let usual = crossing_name(usual);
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

    /// The size of the marks of one point, if there are any.
    fn crossing_size_field(&mut self, ui: &mut egui::Ui, spot: &[Crossing]) {
        let marked = |c: &&Crossing| !matches!(c.style, CrossingStyle::Hops | CrossingStyle::Plain);
        let Some(first) = spot.iter().find(marked) else {
            return;
        };
        properties_ui::title(ui, tr("Size"));
        let mut size = first.size;
        let mut chosen = size_slider(ui, &mut size).then_some(Some(size));
        let own = |c: &Crossing| self.net.crossing_size(c.ids, c.nth).is_some();
        if ui
            .add_enabled(spot.iter().any(own), egui::Button::new(tr("As the others")))
            .on_hover_text(tr("The size chosen for all crossings in the menu View"))
            .clicked()
        {
            chosen = Some(None);
        }
        if let Some(size) = chosen {
            for c in spot {
                self.net.set_crossing_size(c.ids, c.nth, size);
            }
        }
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
        // The three lines bend there.
        assert_eq!(app.bends_at(Pos2::new(99.0, 100.0)).len(), 3);
        // The size apart from the style; both given up, nothing is kept.
        app.crossing_size = 11.0;
        let one = &spot[0];
        let size = |app: &App| app.crossings_shown()[0].size;
        assert!((size(&app) - 11.0).abs() < 0.01);
        app.net.set_crossing_size(one.ids, one.nth, Some(20.0));
        assert!((size(&app) - 20.0).abs() < 0.01);
        assert_eq!(app.crossings_shown()[0].style, CrossingStyle::Plain);
        for c in &spot {
            app.net.set_crossing(c.ids, c.nth, None);
        }
        assert_eq!(app.net.crossings.len(), 1);
        app.net.set_crossing_size(one.ids, one.nth, None);
        assert!(app.net.crossings.is_empty());
        assert!(!app.pick_crossing(Pos2::new(0.0, 0.0), 6.0));
        assert!(app.crossings_selected().is_empty());
    }
    #[test]
    fn crossings_of_links_have_a_look_of_their_own() {
        let mut app = App::default();
        let net = &mut app.net;
        // Two arcs that cross, and below them two links that do.
        for (y, z) in [(0.0, 100.0), (100.0, 0.0)] {
            let p = diagram::add_place(net, Pos2::new(0.0, y));
            let t = diagram::add_transition(net, Pos2::new(200.0, z));
            diagram::connect(net, p, t, "standard");
        }
        for (x, y) in [(0.0, 300.0), (200.0, 300.0), (0.0, 500.0), (200.0, 500.0)] {
            diagram::add_place(net, Pos2::new(x, y));
        }
        let places = [2, 3, 4, 5].map(diagram::place_id);
        for (from, to) in [(0, 3), (1, 2)] {
            diagram::connect_reference(net, places[from], places[to]);
        }
        net.view = petri_core::View::Objects;
        app.show_links = true;
        (app.crossings, app.crossing_size) = (CrossingStyle::Dots, 6.0);
        (app.link_crossings, app.link_crossing_size) = (CrossingStyle::Crosses, 14.0);
        let looks = |app: &App| -> Vec<(CrossingStyle, f32)> {
            (app.crossings_shown().iter())
                .map(|c| (c.style, c.size))
                .collect()
        };
        let expected = [(CrossingStyle::Dots, 6.0), (CrossingStyle::Crosses, 14.0)];
        assert_eq!(looks(&app), expected);
        // One selected keeps its links in sight, whether links are shown or not.
        app.show_links = false;
        app.selection = vec![Selection::Link(places[0]), Selection::Link(places[1])];
        assert!(app.pick_crossing(Pos2::new(100.0, 400.0), 6.0));
        assert!(app.selection.is_empty());
        assert_eq!(app.crossings_selected().len(), 1);
        let (ids, nth) = app.selected_crossing().unwrap();
        app.net.set_crossing(ids, nth, Some(CrossingStyle::Plain));
        assert_eq!(app.crossings_selected()[0].style, CrossingStyle::Plain);
    }
}
