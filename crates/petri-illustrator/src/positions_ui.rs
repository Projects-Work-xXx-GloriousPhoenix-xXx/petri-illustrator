//! Exact places on the canvas, typed in the panel on the right: of a node, and of the points a line
//! bends at.

use crate::app::App;
use crate::diagram::{self, Node};
use crate::geometry;
use crate::i18n::tr;
use crate::{properties_ui, tools_ui};
use eframe::egui::{self, DragValue, Pos2, Vec2};

/// The fields of a point. A number typed counts when it is finished, not by its first digits.
/// Returns whether it changed.
fn point(ui: &mut egui::Ui, at: &mut Pos2) -> bool {
    let before = *at;
    for (name, value) in [("X", &mut at.x), ("Y", &mut at.y)] {
        ui.label(name);
        let field = DragValue::new(value)
            .speed(0.5)
            .max_decimals(1)
            .update_while_editing(false);
        tools_ui::number(ui, field);
    }
    *at != before
}

/// The points a line bends at, from its beginning: each may be typed, or taken out; or all go to
/// the grid at once. Returns whether anything changed.
pub(crate) fn bends(ui: &mut egui::Ui, points: &mut Vec<Pos2>) -> bool {
    if points.is_empty() {
        return false;
    }
    let mut changed = false;
    let mut gone = None;
    properties_ui::group(ui, "line", tr("Bends"), |ui| {
        for (i, at) in points.iter_mut().enumerate() {
            ui.label((i + 1).to_string());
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
            let mut output = ctx.run_ui(input, |ui| changed = bends(ui, points));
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
