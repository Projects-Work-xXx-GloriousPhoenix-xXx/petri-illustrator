//! The panel of an instance and of what is in it.

use crate::app::App;
use crate::diagram::{Node, Selection};
use crate::i18n::{tr, trf};
use crate::{diagram, templates};
use eframe::egui;
use eframe::egui::RichText;
use petri_core::{Direction, Net, ObjectId, ParameterTarget, ParameterValue, PlaceId, Template};

impl App {
    /// The instance whose node or arc `selection` is, if any.
    pub(crate) fn locked_instance(&self, selection: Selection) -> Option<ObjectId> {
        match selection {
            Selection::Node(n) if templates::in_instance(&self.net, n) => n
                .object(&self.net)
                .and_then(|o| templates::instance_root(&self.net, o)),
            Selection::Arc(i) => {
                let arc = self.net.arcs.get(i)?;
                [Node::Transition(arc.transition), Node::Place(arc.place)]
                    .into_iter()
                    .find(|&n| templates::in_instance(&self.net, n))
                    .and_then(|n| n.object(&self.net))
                    .and_then(|o| templates::instance_root(&self.net, o))
            }
            _ => None,
        }
    }

    /// The panel of a node or arc of an instance: what it is, its parameter values, and for an
    /// input, where it is connected.
    pub(crate) fn instance_item(&mut self, ui: &mut egui::Ui, selection: Selection, o: ObjectId) {
        let object_name = self.net.objects[o.0 as usize].name.clone();
        let Some(template) = templates::template_of(&self.net, o).cloned() else {
            return;
        };
        let (heading, name) = match selection {
            Selection::Node(Node::Place(p)) => (tr("Place"), self.net.place_name(p).to_owned()),
            Selection::Node(n @ Node::Transition(_)) => {
                (tr("Transition"), n.name(&self.net).to_owned())
            }
            Selection::Arc(i) => {
                let arc = &self.net.arcs[i];
                let place = self.net.place_name(arc.place).to_owned();
                let transition = Node::Transition(arc.transition).name(&self.net).to_owned();
                let text = match arc.direction {
                    Direction::Input => format!("{place} → {transition}"),
                    Direction::Output => format!("{transition} → {place}"),
                };
                (tr("Arc"), text)
            }
            Selection::Object(_) | Selection::Link(_) => return,
        };
        ui.heading(heading);
        ui.label(RichText::new(name).strong());
        ui.label(
            RichText::new(trf!(
                "In {object_name}, an instance of {name}: it comes from the template.",
                object_name,
                name = template.name
            ))
            .weak(),
        );
        self.describe(ui, selection);
        match selection {
            Selection::Arc(i) => {
                self.bend_fields(ui);
                self.arc_color(ui, &[i]);
                self.arc_line(ui, i);
            }
            Selection::Node(n) => {
                if let Node::Place(p) = n
                    && self.can_draw()
                {
                    self.instance_shared(ui, o, p);
                }
                self.instance_label(ui, o, n);
                // In the views of the objects it is where its template has it.
                if self.net.view == petri_core::View::Net {
                    self.node_position(ui, n);
                }
                self.node_color(ui, &[n]);
                self.node_arc_colors(ui, n);
                if let Node::Place(p) = n {
                    self.node_link_colors(ui, p);
                }
            }
            Selection::Object(_) | Selection::Link(_) => {}
        }

        // Where an input is connected.
        if let Selection::Node(Node::Place(p)) = selection
            && self.can_draw()
        {
            let role = self.net.places[p.0 as usize].role;
            if role.is_some_and(|r| template.inputs.contains(&r)) {
                self.input_picker(ui, p, o);
            }
        }

        // Parameters of this node or arc.
        let roles = |net: &Net, n: Node| match n {
            Node::Place(p) => net.places[p.0 as usize].role,
            Node::Transition(t) => net.transitions[t.0 as usize].role,
        };
        let here: Vec<usize> = template
            .parameters
            .iter()
            .enumerate()
            .filter(|(_, p)| match (p.target, selection) {
                (
                    ParameterTarget::Delay { transition }
                    | ParameterTarget::Priority { transition }
                    | ParameterTarget::Channels { transition }
                    | ParameterTarget::Probability { transition },
                    Selection::Node(n @ Node::Transition(_)),
                ) => roles(&self.net, n) == Some(transition),
                (ParameterTarget::Tokens { place }, Selection::Node(n @ Node::Place(_))) => {
                    roles(&self.net, n) == Some(place)
                }
                (
                    ParameterTarget::Weight {
                        place,
                        transition,
                        direction,
                    },
                    Selection::Arc(i),
                ) => {
                    let arc = &self.net.arcs[i];
                    arc.direction == direction
                        && roles(&self.net, Node::Place(arc.place)) == Some(place)
                        && roles(&self.net, Node::Transition(arc.transition)) == Some(transition)
                }
                _ => false,
            })
            .map(|(i, _)| i)
            .collect();
        if !here.is_empty() {
            ui.separator();
            ui.label(RichText::new(trf!("Parameters of {object_name}", object_name)).strong());
            self.values_editor(ui, o, &template, &here);
        }
        ui.separator();
        self.template_buttons(ui, o, &template.name);
    }

    /// Whether `p`, a place of instance `o`, is one for all the copies: a mark of its template.
    fn instance_shared(&mut self, ui: &mut egui::Ui, o: ObjectId, p: petri_core::PlaceId) {
        let place = &self.net.places[p.0 as usize];
        // In a template's tab it is that of the template inside, edited in its own tab.
        if self.tab.is_some() || place.reference.is_some() {
            return;
        }
        let mut shared = place.shared;
        ui.add_space(6.0);
        let changed = crate::tools_ui::check(ui, &mut shared, tr("Shared by all the copies"))
            .on_hover_text(crate::app::shared_hint())
            .changed();
        if changed && templates::set_template_shared(&mut self.net, o, p, shared) {
            self.expected = true;
        }
    }

    /// Where the name of `n`, a node of instance `o`, is drawn: its own in the view of the net, its
    /// template's in the views of the objects.
    fn instance_label(&mut self, ui: &mut egui::Ui, o: ObjectId, n: Node) {
        // In a template's tab it is that of the template inside, edited in its own tab.
        if self.tab.is_some() {
            return;
        }
        let before = n.label(&self.net);
        let mut label = before;
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.label(tr("Label")).on_hover_text(tr(
                "Where the name is drawn; auto avoids arcs and other nodes",
            ));
            crate::app::label_picker(ui, &mut label);
        });
        let own = self.net.view == petri_core::View::Net;
        if !own {
            ui.label(RichText::new(tr("The same in every instance.")).weak());
        }
        if label == before {
            return;
        }
        if own {
            n.set_label(&mut self.net, label);
        } else if templates::set_template_label(&mut self.net, o, n, label) {
            self.expected = true;
        }
    }

    /// The fields of a node or arc, read only.
    fn describe(&self, ui: &mut egui::Ui, selection: Selection) {
        let net = &self.net;
        let lines: Vec<String> = match selection {
            Selection::Node(Node::Place(p)) => {
                let place = &net.places[p.0 as usize];
                if place.reference.is_some() {
                    Vec::new()
                } else {
                    let mut lines = vec![trf!(
                        "Initial tokens: {initial_tokens}",
                        initial_tokens = place.initial_tokens
                    )];
                    // Elsewhere a checkbox says it (see `instance_shared`).
                    if place.shared && self.tab.is_some() {
                        lines.push(tr("Shared by all the copies").to_owned());
                    }
                    lines
                }
            }
            Selection::Node(Node::Transition(t)) => {
                let t = &net.transitions[t.0 as usize];
                vec![
                    trf!("Priority: {priority}", priority = t.priority),
                    crate::canvas::delay_text(&t.delay),
                    trf!(
                        "Channels: {a}",
                        a = t
                            .channels
                            .map_or(tr("no limit").to_owned(), |c| c.to_string())
                    ),
                ]
            }
            Selection::Arc(i) => {
                let arc = &net.arcs[i];
                vec![
                    trf!("Kind: {kind}", kind = crate::i18n::kind(&arc.kind)),
                    trf!("Weight: {weight}", weight = arc.weight),
                ]
            }
            Selection::Object(_) | Selection::Link(_) => Vec::new(),
        };
        for line in lines {
            ui.label(line);
        }
    }

    /// Where input place `p` of instance `o` is connected: to a place outside the object, or
    /// nowhere (a place of its own).
    fn input_picker(&mut self, ui: &mut egui::Ui, p: PlaceId, o: ObjectId) {
        let net = &self.net;
        let targets: Vec<(PlaceId, String)> = (0..net.places.len())
            .map(diagram::place_id)
            .filter(|&q| net.places[q.0 as usize].reference.is_none())
            .filter(|&q| Node::Place(q).object(net) != Some(o))
            .map(|q| (q, net.qualified_place_name(q)))
            .collect();
        // Of an object ×N also its own places, in the next copy.
        let next: Vec<(PlaceId, String)> = (0..net.places.len())
            .map(diagram::place_id)
            .filter(|&q| self.tab.is_none() && net.next_copy_between(p, q).is_some())
            .filter(|&q| Node::Place(q).object(net) == Some(o))
            .map(|q| (q, crate::copies_ui::next_copy_name(net, q)))
            .collect();
        let current = net.places[p.0 as usize].reference;
        let text = current.map_or(tr("Not connected (own place)").to_owned(), |q| {
            if net.next_copy_of(p).is_some() {
                crate::copies_ui::next_copy_name(net, q)
            } else {
                net.qualified_place_name(q)
            }
        });
        let mut chosen = current;
        ui.horizontal(|ui| {
            ui.label(tr("Connected to")).on_hover_text(tr(
                "An input of the template: the place of another object it stands for. You can \
                 also draw a line from it to a place",
            ));
            crate::tools_ui::field(ui, |ui| {
                crate::tools_ui::dropdown("input-target")
                    .selected_text(text)
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut chosen, None, tr("Not connected (own place)"));
                        for (q, name) in next.iter().chain(&targets) {
                            ui.selectable_value(&mut chosen, Some(*q), name);
                        }
                    });
            });
        });
        if chosen != current {
            if let Some((q, _)) = next.iter().find(|(q, _)| chosen == Some(*q)) {
                diagram::link_next(&mut self.net, p, *q);
            } else {
                let place = &mut self.net.places[p.0 as usize];
                place.reference = chosen;
                place.next_copy = false;
                place.line = place.line.redrawn(None);
            }
            self.expected = true;
        }
    }

    /// Editors of parameters `which` of `template` for instance `o`.
    pub(super) fn values_editor(
        &mut self,
        ui: &mut egui::Ui,
        o: ObjectId,
        template: &Template,
        which: &[usize],
    ) {
        for &i in which {
            let parameter = &template.parameters[i];
            let Some(default) = templates::template_value(template, parameter) else {
                continue;
            };
            let own = self.net.objects[o.0 as usize]
                .values
                .get(&parameter.name)
                .cloned();
            let mut value = own.clone().unwrap_or_else(|| default.clone());
            let mut reset = false;
            ui.horizontal(|ui| {
                ui.label(&parameter.name);
                if own.is_some()
                    && crate::tools_ui::quiet_icon(
                        ui,
                        crate::tools_ui::paint_reset,
                        tr("Back to the template\'s value"),
                    )
                    .on_hover_text(tr("Back to the template's value"))
                    .clicked()
                {
                    reset = true;
                }
            });
            // Cleared, a field goes back to the template's value.
            let base = crate::copies_ui::base_of(&default);
            let usual = match &default {
                ParameterValue::Delay(d) => d.clone(),
                _ => petri_core::Delay::default(),
            };
            // Two delays have a choice of the law each.
            ui.push_id((o, i), |ui| match &mut value {
                ParameterValue::Delay(d) => crate::simulate::delay_editor(ui, d, &usual),
                ParameterValue::Number(n) => {
                    crate::tools_ui::number(ui, base, egui::DragValue::new(n).speed(0.1));
                }
                ParameterValue::Tokens(n) => {
                    crate::tools_ui::count(ui, base, egui::DragValue::new(n).speed(0.1));
                }
                ParameterValue::Channels(c) => crate::simulate::channels_editor(ui, c),
                ParameterValue::Probability(p) => crate::simulate::probability_editor(ui, base, p),
            });
            if matches!(parameter.target, ParameterTarget::Weight { .. })
                && let ParameterValue::Number(n) = &mut value
                && *n == 0
            {
                *n = 1;
            }
            // A value set here no longer follows a model parameter (see the table of copies).
            if reset || value != own.clone().unwrap_or_else(|| default.clone()) {
                crate::copies_ui::set_symbol(&mut self.net, o, &parameter.name, 0, None);
            }
            let values = &mut self.net.objects[o.0 as usize].values;
            if reset {
                values.remove(&parameter.name);
                self.expected = true;
            } else if own.as_ref() != Some(&value) && value != default {
                values.insert(parameter.name.clone(), value);
                self.expected = true;
            } else if own.is_some() && value == default {
                values.remove(&parameter.name);
                self.expected = true;
            }
        }
    }
}
