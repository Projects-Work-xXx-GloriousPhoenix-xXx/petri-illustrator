//! The colours of nodes, arcs and links in the panel: of one, or of all arcs into and out of a node.

mod chooser;
#[cfg(test)]
mod tests;

use crate::app::App;
use crate::diagram::{Node, Selection};
use crate::i18n::tr;
use crate::properties_ui;
use chooser::{Usual, color_button};
use eframe::egui;
use eframe::egui::Color32;
use petri_core::{Direction, Net, NodeColors, PlaceId, Rgb, View};

pub(crate) use chooser::{ink_on, shown, swatch_button};

/// The arcs that go into the node (`into`) or out of it. In the view of the net, those of its
/// reference places too, which lie under it there.
pub(crate) fn arcs_at(net: &Net, node: Node, into: bool) -> Vec<usize> {
    let fused = net.view == petri_core::View::Net;
    (net.arcs.iter().enumerate())
        .filter(|(_, a)| match node {
            Node::Place(p) => {
                (a.direction == Direction::Output) == into
                    && (a.place == p || fused && net.resolve(a.place) == net.resolve(p))
            }
            Node::Transition(t) => (a.direction == Direction::Input) == into && a.transition == t,
        })
        .map(|(i, _)| i)
        .collect()
}

/// The reference places whose links go from place `p` or to it, in the views that draw them.
fn links_at(net: &Net, p: PlaceId) -> Vec<PlaceId> {
    if net.view == View::Net {
        return Vec::new();
    }
    (crate::diagram::links(net))
        .filter(|&(from, to)| {
            from == p || to == p || (net.places[from.0 as usize].copy_references).contains(&Some(p))
        })
        .map(|(from, _)| from)
        .collect()
}

/// The colour that all of `colors` are, or `None` if they differ.
fn common(mut colors: impl Iterator<Item = Option<Rgb>>) -> Option<Option<Rgb>> {
    let first = colors.next()?;
    colors.all(|c| c == first).then_some(first)
}

impl App {
    /// The colours of `nodes` themselves, of their outline and inside. Those an instance inside
    /// a template brings have theirs from their own template.
    pub(crate) fn node_color(&mut self, ui: &mut egui::Ui, nodes: &[Node]) {
        let nodes: Vec<Node> = (nodes.iter().copied())
            .filter(|&n| self.tab.is_none() || self.locked_instance(Selection::Node(n)).is_none())
            .collect();
        if nodes.is_empty() {
            return;
        }
        let net = &self.net;
        // A reference without a colour is drawn in that of its place.
        let place = match nodes.as_slice() {
            [n @ Node::Place(p)] if net.places[p.0 as usize].reference.is_some() => {
                Some(n.drawn_color(net))
            }
            _ => None,
        };
        let places = nodes.iter().all(|n| matches!(n, Node::Place(_)));
        let ink = ui.visuals().text_color();
        let paper = if places {
            ui.visuals().window_fill
        } else {
            ink
        };
        let of_place = tr("The colour of the place it stands for");
        let usual = |of: Option<Option<Rgb>>, usual: Color32, hint| Usual {
            ink: of.flatten().map_or(usual, shown),
            hint: if of.is_some() { of_place } else { hint },
        };
        let black = tr("The colour of the drawing: black, or light in the dark theme");
        let outline = usual(place.map(|c| c.outline), ink, black);
        let empty = tr("The usual one: places are empty, transitions black");
        let fill = usual(place.map(|c| c.fill), paper, empty);
        let all =
            |of: fn(NodeColors) -> Option<Rgb>| common(nodes.iter().map(|n| of(n.color(net))));
        let (outlines, fills) = (all(|c| c.outline), all(|c| c.fill));
        let (mut new_outline, mut new_fill) = (None, None);
        properties_ui::group(ui, "node-color", tr("Colour"), |ui| {
            ui.label(tr("Outline"));
            new_outline = ui
                .push_id("outline", |ui| color_button(ui, outlines, &outline))
                .inner;
            ui.end_row();
            ui.label(tr("Fill"));
            new_fill = ui
                .push_id("fill", |ui| color_button(ui, fills, &fill))
                .inner;
            ui.end_row();
        });
        for n in nodes {
            if let Some(new) = new_outline {
                n.color_mut(&mut self.net).outline = new;
            }
            if let Some(new) = new_fill {
                n.color_mut(&mut self.net).fill = new;
            }
        }
    }

    /// Whether the user may colour arc `i`: in a template, not those an instance inside it brings.
    pub(crate) fn may_color(&self, i: usize) -> bool {
        self.tab.is_none() || self.locked_instance(Selection::Arc(i)).is_none()
    }

    fn color_field(&mut self, ui: &mut egui::Ui, arcs: &[usize]) {
        let color = common(arcs.iter().map(|&i| self.net.arcs[i].color));
        let usual = Usual {
            ink: ui.visuals().text_color(),
            hint: tr("The colour of the drawing: black, or light in the dark theme"),
        };
        let new = ui
            .add_enabled_ui(!arcs.is_empty(), |ui| {
                let color = if arcs.is_empty() { Some(None) } else { color };
                color_button(ui, color, &usual)
            })
            .inner;
        if let Some(new) = new {
            for &i in arcs {
                self.net.arcs[i].color = new;
            }
        }
    }

    /// The colour of the links of the reference places `links`, in a group of its own.
    pub(crate) fn link_color(&mut self, ui: &mut egui::Ui, title: &str, links: &[PlaceId]) {
        if links.is_empty() {
            return;
        }
        let color = common((links.iter()).map(|p| self.net.places[p.0 as usize].line.color));
        let usual = Usual {
            ink: ui.visuals().selection.stroke.color,
            hint: tr("The usual colour of links: blue"),
        };
        let mut new = None;
        properties_ui::group(ui, "link-color", title, |ui| {
            ui.label(if links.len() == 1 {
                tr("Line")
            } else {
                tr("All")
            });
            new = color_button(ui, color, &usual);
            ui.end_row();
        });
        if let Some(new) = new {
            for p in links {
                self.net.places[p.0 as usize].line.color = new;
            }
        }
    }

    /// The colour of the links to other objects from a place or to it.
    pub(crate) fn node_link_colors(&mut self, ui: &mut egui::Ui, p: PlaceId) {
        let links = links_at(&self.net, p);
        self.link_color(ui, tr("Colour of links"), &links);
    }

    /// The arcs selected whose looks the user may change.
    pub(crate) fn selected_arcs(&self) -> Vec<usize> {
        (self.selection.iter())
            .filter_map(|s| match *s {
                Selection::Arc(i) if self.may_color(i) => Some(i),
                _ => None,
            })
            .collect()
    }

    /// Which arcs `arcs` are drawn over: the number of their layer, and the ways to the ends.
    fn order_field(&mut self, ui: &mut egui::Ui, arcs: &[usize]) {
        let first = self.net.arcs[arcs[0]].order;
        let same = arcs.iter().all(|&i| self.net.arcs[i].order == first);
        ui.horizontal(|ui| {
            let mut order = first;
            let mut field = egui::DragValue::new(&mut order)
                .speed(0.1)
                .update_while_editing(false);
            if !same {
                field = field.custom_formatter(|_, _| "…".to_owned());
            }
            if crate::tools_ui::number(ui, 0.0, field).changed() {
                for &i in arcs {
                    self.net.arcs[i].order = order;
                }
            }
            for (over, name, hint) in [
                (true, tr("To front"), tr("Over all the other arcs")),
                (false, tr("To back"), tr("Under all the other arcs")),
            ] {
                if ui.small_button(name).on_hover_text(hint).clicked() {
                    crate::diagram::put_over(&mut self.net.arcs, arcs, over);
                }
            }
        });
    }

    /// The colour and the layer of some arcs, in a group of its own.
    pub(crate) fn arc_color(&mut self, ui: &mut egui::Ui, arcs: &[usize]) {
        let arcs: Vec<usize> = (arcs.iter().copied())
            .filter(|&i| self.may_color(i))
            .collect();
        if arcs.is_empty() {
            return;
        }
        properties_ui::group(ui, "arc-color", tr("Colour"), |ui| {
            ui.label(tr("Line"));
            self.color_field(ui, &arcs);
            ui.end_row();
            ui.label(tr("Layer")).on_hover_text(tr(
                "Where lines cross, the arc of the higher layer is drawn over the other",
            ));
            self.order_field(ui, &arcs);
            ui.end_row();
        });
    }

    /// The colours of the arcs into and out of a node: one for both, or one each.
    pub(crate) fn node_arc_colors(&mut self, ui: &mut egui::Ui, node: Node) {
        let [into, out] = [true, false].map(|into| {
            let mut arcs = arcs_at(&self.net, node, into);
            arcs.retain(|&i| self.may_color(i));
            arcs
        });
        if into.is_empty() && out.is_empty() {
            return;
        }
        properties_ui::group(ui, "node-arc-colors", tr("Colour of arcs"), |ui| {
            if self.arc_colors_apart {
                ui.label(tr("Incoming"));
                ui.push_id("into", |ui| self.color_field(ui, &into));
                ui.end_row();
                ui.label(tr("Outgoing"));
                ui.push_id("out", |ui| self.color_field(ui, &out));
                ui.end_row();
            } else {
                ui.label(tr("All"));
                let all: Vec<usize> = into.iter().chain(&out).copied().collect();
                ui.push_id("all", |ui| self.color_field(ui, &all));
                ui.end_row();
            }
        });
        let mut together = !self.arc_colors_apart;
        ui.checkbox(&mut together, tr("Incoming and outgoing alike"))
            .on_hover_text(tr(
                "Off: a colour for the arcs into this node and another for those out of it",
            ));
        self.arc_colors_apart = !together;
    }
}
