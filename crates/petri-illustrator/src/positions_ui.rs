//! Exact places on the canvas, typed in the panel on the right: of a node, and of the points a line
//! bends at.

use crate::app::App;
use crate::diagram::{self, Node, Selection};
use crate::geometry;
use crate::i18n::{tr, trf};
use crate::{properties_ui, tools_ui};
use eframe::egui::{self, DragValue, Pos2, Vec2};

/// The fields of a point. A number typed counts when it is finished, not by its first digits.
/// Returns whether it changed.
pub(crate) fn point(ui: &mut egui::Ui, at: &mut Pos2) -> bool {
    let before = *at;
    for (name, value) in [("X", &mut at.x), ("Y", &mut at.y)] {
        ui.label(name);
        let field = DragValue::new(value)
            .speed(0.5)
            .max_decimals(1)
            .update_while_editing(false);
        // Nowhere is usual: cleared, it stays where it was.
        tools_ui::number(ui, f64::NAN, field);
    }
    *at != before
}

/// The points a line bends at, from its beginning: each may be typed, or taken out; or all go to
/// the grid at once. Its number chooses a bend, which is then `selected`. Returns whether anything
/// changed.
fn bends(ui: &mut egui::Ui, points: &mut Vec<Pos2>, selected: &mut Option<usize>) -> bool {
    if points.is_empty() {
        return false;
    }
    let mut changed = false;
    let mut gone = None;
    properties_ui::group(ui, "line", tr("Bends"), |ui| {
        for (i, at) in points.iter_mut().enumerate() {
            let chosen = *selected == Some(i);
            if ui
                .selectable_label(chosen, (i + 1).to_string())
                .on_hover_text(tr("Shows this bend on the canvas"))
                .clicked()
            {
                *selected = (!chosen).then_some(i);
            }
            ui.horizontal(|ui| {
                changed |= point(ui, at);
                if tools_ui::quiet_icon(ui, tools_ui::paint_cross, tr("Remove"))
                    .on_hover_text(tr("Take out this bend"))
                    .clicked()
                {
                    gone = Some(i);
                }
            });
            ui.end_row();
        }
    });
    if let Some(i) = gone {
        points.remove(i);
        *selected = None;
        changed = true;
    }
    let on_grid: Vec<Pos2> = (points.iter())
        .map(|&p| geometry::snap(p, crate::canvas::SNAP))
        .collect();
    ui.add_space(4.0);
    if ui
        .add_enabled(
            on_grid != *points,
            egui::Button::new(tr("Align to the grid")),
        )
        .on_hover_text(tr("Moves every bend to the nearest point of the grid"))
        .clicked()
    {
        *points = on_grid;
        changed = true;
    }
    changed
}

/// Moves `n` alone to `to`, as dragging it does.
fn put(net: &mut petri_core::Net, n: Node, to: Pos2) {
    let step: Vec2 = to - n.position(net);
    diagram::hold_bends(net, &[n], step);
    n.set_position(net, to);
}

impl App {
    /// The points that the line of `item`, an arc or a link, bends at in the view shown.
    pub(crate) fn bends_of(&self, item: Selection) -> Vec<Pos2> {
        match item {
            Selection::Arc(i) => {
                (self.net.arcs.get(i)).map_or_else(Vec::new, |arc| diagram::bends(&self.net, arc))
            }
            Selection::Link(r) => (self.net.places.get(r.0 as usize))
                .map(|p| &p.line.route(self.net.view).bends)
                .map_or_else(Vec::new, |b| b.iter().map(|&b| b.into()).collect()),
            Selection::Node(_) | Selection::Object(_) => Vec::new(),
        }
    }

    pub(crate) fn set_bends_of(&mut self, item: Selection, points: Vec<Pos2>) {
        match item {
            Selection::Arc(i) => diagram::set_bends(&mut self.net, i, &points),
            Selection::Link(r) => {
                let view = self.net.view;
                self.net.places[r.0 as usize].line.route_mut(view).bends =
                    points.into_iter().map(Into::into).collect();
            }
            Selection::Node(_) | Selection::Object(_) => {}
        }
    }

    /// Selects bend `bend` of the line of `item`, which is the only thing selected.
    pub(crate) fn select_bend(&mut self, item: Selection, bend: Option<usize>) {
        self.bend = bend.map(|bend| (item, bend));
    }

    /// The bend selected, of the line that alone is.
    pub(crate) fn selected_bend(&self) -> Option<(Selection, usize)> {
        self.bend
            .filter(|&(item, i)| self.single() == Some(item) && i < self.bends_of(item).len())
    }

    /// What the key Del does: takes out the bend selected, or else deletes the selection.
    pub(crate) fn delete_key(&mut self) {
        let Some((item, i)) = self.selected_bend() else {
            self.delete_selection();
            return;
        };
        if self.mode == crate::app::Mode::Edit {
            let mut points = self.bends_of(item);
            points.remove(i);
            self.set_bends_of(item, points);
            self.bend = None;
        }
    }

    /// The bends of all lines at point `p` that may be changed here.
    pub(crate) fn bends_at(&self, p: Pos2) -> Vec<(Selection, usize)> {
        let folded = |n: Node| n.folded_into(&self.net).is_some();
        let arcs = (self.net.arcs.iter().enumerate())
            .filter(|(i, a)| {
                self.may_color(*i)
                    && !folded(Node::Place(a.place))
                    && !folded(Node::Transition(a.transition))
            })
            .map(|(i, _)| Selection::Arc(i));
        let links = (self.net.places.iter().enumerate())
            .filter(|(_, p)| p.reference.is_some() && self.net.view != petri_core::View::Net)
            .map(|(i, _)| Selection::Link(diagram::place_id(i)));
        (arcs.chain(links))
            .flat_map(|item| {
                (self.bends_of(item).into_iter().enumerate())
                    .filter(move |(_, b)| b.distance(p) <= crate::links::SAME_POINT)
                    .map(move |(i, _)| (item, i))
            })
            .collect()
    }

    /// Moves bend `i` of `item` to `to`, with those of other lines at the same point if
    /// `together`.
    fn move_bend(&mut self, item: Selection, i: usize, to: Pos2, together: bool) {
        let Some(&at) = self.bends_of(item).get(i) else {
            return;
        };
        let mut all = vec![(item, i)];
        if together {
            all.extend(self.bends_at(at).into_iter().filter(|&b| b != (item, i)));
        }
        for (item, i) in all {
            let mut points = self.bends_of(item);
            points[i] = to;
            self.set_bends_of(item, points);
        }
    }

    /// The place of bend `i` of `item`, under `title`; where other lines bend at the same point,
    /// they go along if so chosen, and each can be selected.
    pub(crate) fn bend_position(
        &mut self,
        ui: &mut egui::Ui,
        item: Selection,
        i: usize,
        title: &str,
    ) {
        let mut at = self.bends_of(item)[i];
        let others: Vec<(Selection, usize)> = (self.bends_at(at).into_iter())
            .filter(|&(other, _)| other != item)
            .collect();
        let mut changed = false;
        properties_ui::group(ui, "bend", title, |ui| {
            ui.label(tr("Position"));
            ui.horizontal(|ui| changed = point(ui, &mut at));
            ui.end_row();
        });
        if changed {
            self.move_bend(item, i, at, self.bends_together);
        }
        if others.is_empty() {
            return;
        }
        ui.checkbox(&mut self.bends_together, tr("With the other lines"))
            .on_hover_text(tr(
                "Other lines bend at the same point: their bends go along. Off: this line's alone",
            ));
        ui.label(egui::RichText::new(tr("Bend here too:")).weak());
        for (other, i) in others {
            let id = match other {
                Selection::Arc(a) => (&self.net.arcs[a]).into(),
                Selection::Link(r) => petri_core::LineId::Link(r),
                Selection::Node(_) | Selection::Object(_) => continue,
            };
            let name = crate::crossings_ui::line_name(&self.net, id);
            if (ui
                .link(name)
                .on_hover_text(tr("Selects this line and its bend here")))
            .clicked()
            {
                self.selection = vec![other];
                self.select_bend(other, Some(i));
            }
        }
    }

    /// The bend selected, first in the panel of its line.
    pub(crate) fn bend_fields(&mut self, ui: &mut egui::Ui) {
        let Some((item, i)) = self.selected_bend() else {
            return;
        };
        let of = trf!("Bend {i} of {n}", i = i + 1, n = self.bends_of(item).len());
        self.bend_position(ui, item, i, &of);
        ui.add_space(4.0);
        if ui
            .button(tr("Delete bend"))
            .on_hover_text(tr("Or the key Del; the line itself stays"))
            .clicked()
        {
            self.delete_key();
        }
    }

    /// The bends of the line of `item`, an arc or a link.
    pub(crate) fn bend_list(&mut self, ui: &mut egui::Ui, item: Selection) {
        let mut points = self.bends_of(item);
        let before = self.selected_bend().map(|(_, i)| i);
        let mut selected = before;
        if bends(ui, &mut points, &mut selected) {
            self.set_bends_of(item, points);
        }
        if selected != before {
            self.select_bend(item, selected);
        }
    }

    /// Where node `n` is in the view shown.
    pub(crate) fn node_position(&mut self, ui: &mut egui::Ui, n: Node) {
        let mut at = n.position(&self.net);
        let mut changed = false;
        properties_ui::group(ui, "node", tr("Position"), |ui| {
            ui.label(tr("Centre"))
                .on_hover_text(tr("In this view; the lines of the grid are 20 apart"));
            ui.horizontal(|ui| changed = point(ui, &mut at));
            ui.end_row();
        });
        if changed {
            put(&mut self.net, n, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use petri_core::{Net, View};

    /// The answer of a frame with the points in a panel, after a click on what is called `name`.
    fn click(points: &mut Vec<Pos2>, name: &str) -> bool {
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut frame = |events: Vec<egui::Event>| {
            let mut changed = false;
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut output = ctx.run_ui(input, |ui| changed = bends(ui, points, &mut None));
            output.textures_delta.clear();
            (changed, output)
        };
        let (_, output) = frame(Vec::new());
        let update = output.platform_output.accesskit_update.unwrap();
        let (_, node) = (update.nodes.iter())
            .find(|(_, node)| node.label() == Some(name))
            .unwrap();
        let r = node.bounds().unwrap();
        #[expect(clippy::cast_possible_truncation, reason = "a place in the window")]
        let pos = Pos2::new(((r.x0 + r.x1) / 2.0) as f32, ((r.y0 + r.y1) / 2.0) as f32);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        frame(vec![egui::Event::PointerMoved(pos)]);
        frame(vec![button(true)]);
        frame(vec![button(false)]).0
    }

    #[test]
    fn bends_at_one_point_go_together_or_alone() {
        let mut app = App::default();
        for x in [0.0, 200.0] {
            let p = diagram::add_place(&mut app.net, Pos2::new(x, 0.0));
            let t = diagram::add_transition(&mut app.net, Pos2::new(100.0, 300.0 + x));
            diagram::connect(&mut app.net, p, t, "standard");
        }
        let at = Pos2::new(100.0, 100.0);
        let arcs = [Selection::Arc(0), Selection::Arc(1)];
        for arc in arcs {
            app.set_bends_of(arc, vec![at]);
        }
        assert_eq!(app.bends_at(at), arcs.map(|a| (a, 0)));
        let to = Pos2::new(110.0, 120.0);
        app.move_bend(arcs[1], 0, to, true);
        assert_eq!(arcs.map(|a| app.bends_of(a)[0]), [to, to]);
        app.move_bend(arcs[1], 0, at, false);
        assert_eq!(arcs.map(|a| app.bends_of(a)[0]), [to, at]);
    }

    #[test]
    fn bends_go_to_the_grid_or_out() {
        let mut points = vec![Pos2::new(-9.0, 128.0), Pos2::new(-9.0, 104.0)];
        assert!(click(&mut points, "Align to the grid"));
        assert_eq!(points, [Pos2::new(-10.0, 130.0), Pos2::new(-10.0, 100.0)]);
        // There already: nothing to do.
        assert!(!click(&mut points, "Align to the grid"));
        points.truncate(1);
        assert!(click(&mut points, "Remove"));
        assert_eq!(points, []);
    }

    #[test]
    fn a_node_put_elsewhere_leaves_the_bends_where_they_are() {
        let mut net = Net::new("n");
        net.view = View::Net;
        let p = diagram::add_place(&mut net, Pos2::ZERO);
        let t = diagram::add_transition(&mut net, Pos2::new(100.0, 0.0));
        diagram::connect(&mut net, p, t, "standard");
        let bend = Pos2::new(50.0, 40.0);
        diagram::set_bends(&mut net, 0, &[bend]);
        put(&mut net, t, Pos2::new(133.0, 20.0));
        assert_eq!(t.position(&net), Pos2::new(133.0, 20.0));
        assert_eq!(diagram::bends(&net, &net.arcs[0]), [bend]);
    }
}
