//! The properties panel of nodes, arcs and groups.

use super::object_panel::shared_hint;
use super::pickers::{arc_kind_option, object_names, object_picker, view_label_picker};
use super::{App, Mode};
use crate::diagram::{Node, Selection};
use crate::i18n::{tr, trf};
use crate::symbols_ui::bound_field;
use crate::tools_ui::{paint_arc, paint_place, paint_select, paint_transition};
use crate::{diagram, properties_ui};
use eframe::egui;
use eframe::egui::RichText;
use petri_core::{Direction, Orientation, PlaceId};

impl App {
    pub(super) fn properties(&mut self, ui: &mut egui::Ui) {
        egui::ScrollArea::vertical().show(ui, |ui| match self.mode {
            Mode::Edit if self.repeats.is_some() => self.repeats_panel(ui),
            Mode::Edit => self.edit_properties(ui),
            Mode::Play => self.play_properties(ui),
            Mode::Simulate => {
                if self.sim.condition(ui, &mut self.net) {
                    let result = self.sim.wind(&self.net, &self.registry);
                    self.report(result.map(|()| true));
                }
                self.sim.results(ui, &self.net);
            }
        });
    }

    fn edit_properties(&mut self, ui: &mut egui::Ui) {
        if self.tab.is_some() {
            self.template_header(ui);
        } else {
            let name = self.net.name.clone();
            properties_ui::header(ui, tr("Net"), &name, properties_ui::paint_net);
            properties_ui::group(ui, "net", tr("General"), |ui| {
                ui.label(tr("Name"));
                crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut self.net.name));
                ui.end_row();
            });
            crate::symbols_ui::parameters_section(ui, &mut self.net);
            if self.colours_shown() {
                crate::token_colours::colours_section(ui, &mut self.net);
            }
            self.object_priorities(ui);
        }
        ui.label(trf!(
            "{a} places, {b} transitions, {c} arcs",
            a = self.net.places.len(),
            b = self.net.transitions.len(),
            c = self.net.arcs.len()
        ));
        ui.separator();

        let Some(selection) = self.single() else {
            if self.crossing_panel(ui) {
                return;
            }
            if self.selection.is_empty() {
                ui.label(RichText::new(tr("Nothing selected.")).weak());
                ui.label(RichText::new(self.tool.hint()).weak());
            } else {
                self.group_properties(ui);
            }
            return;
        };
        if let Some(o) = self.locked_instance(selection) {
            self.instance_item(ui, selection, o);
            // In a template, a field of an instance inside it may be the template's parameter.
            if self.tab.is_some() {
                self.per_instance(ui, selection);
            }
            return;
        }
        let mut reverse = false;
        let in_objects = self.shows_objects();
        let colours = self.token_colours().to_vec();
        let delete = match selection {
            Selection::Node(Node::Place(id))
                if self.net.places[id.0 as usize].reference.is_some() =>
            {
                self.reference_properties(ui, id)
            }
            Selection::Node(Node::Place(id)) => {
                let objects = object_names(&self.net);
                let names = self.symbol_names();
                let view = self.net.view;
                let in_template = self.tab.is_some();
                let place = &mut self.net.places[id.0 as usize];
                properties_ui::header(ui, tr("Place"), &place.name, paint_place);
                properties_ui::group(ui, "place", tr("General"), |ui| {
                    ui.label(tr("Name"));
                    crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut place.name));
                    ui.end_row();
                    if in_objects {
                        ui.label(tr("Object"));
                        object_picker(ui, "place-object", &objects, &mut place.object);
                        ui.end_row();
                    }
                });
                properties_ui::group(ui, "place", tr("Tokens"), |ui| {
                    ui.label(tr("Initial tokens"));
                    let tokens = &mut place.initial_tokens;
                    bound_field(
                        ui,
                        "place-tokens",
                        &names,
                        &mut place.tokens_symbol,
                        false,
                        |ui| {
                            crate::tools_ui::number(
                                ui,
                                egui::DragValue::new(tokens)
                                    .speed(0.1)
                                    .range(0..=u64::MAX)
                                    .custom_parser(crate::numbers::parse_count),
                            )
                            .on_hover_text(tr(
                                "Any count; you can type 250k or 1.5M. On the canvas large counts \
                             are shown short: 1.5K, 100M.",
                            ));
                        },
                    );
                    ui.end_row();
                    crate::token_colours::place_fields(ui, place, &colours);
                    if in_template || place.object.is_some() {
                        let hint = shared_hint();
                        ui.label(tr("Shared")).on_hover_text(hint);
                        crate::tools_ui::check(ui, &mut place.shared, tr("by all the copies"))
                            .on_hover_text(hint);
                        ui.end_row();
                    }
                });
                properties_ui::group(ui, "place", tr("Look"), |ui| {
                    ui.label(tr("Label")).on_hover_text(tr(
                        "Where the name is drawn; auto avoids arcs and other nodes",
                    ));
                    view_label_picker(ui, view, &mut place.label, &mut place.layouts);
                    ui.end_row();
                });
                self.node_position(ui, Node::Place(id));
                self.node_arc_colors(ui, Node::Place(id));
                self.node_link_colors(ui, id);
                ui.add_space(6.0);
                if in_objects {
                    self.reference_maker(ui, id);
                }
                ui.button(tr("Delete place"))
                    .on_hover_text(tr("Its reference places go with it"))
                    .clicked()
            }
            Selection::Object(o) => self.object_properties(ui, o),
            Selection::Link(r) => {
                self.link_properties(ui, r);
                false
            }
            Selection::Node(Node::Transition(id)) => {
                let objects = object_names(&self.net);
                let names = self.symbol_names();
                let (view, made) = (self.net.view, self.net.views_made());
                let any = self.net.takes_any_colour(id, &self.registry);
                let transition = &mut self.net.transitions[id.0 as usize];
                properties_ui::header(ui, tr("Transition"), &transition.name, paint_transition);
                let symbols = &mut transition.symbols;
                properties_ui::group(ui, "transition", tr("General"), |ui| {
                    ui.label(tr("Name"));
                    crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut transition.name));
                    ui.end_row();
                    if in_objects {
                        ui.label(tr("Object"));
                        object_picker(ui, "transition-object", &objects, &mut transition.object);
                        ui.end_row();
                    }
                });
                properties_ui::group(ui, "transition", tr("Timing"), |ui| {
                    ui.label(tr("Delay"))
                        .on_hover_text(tr("How long a firing takes in the timed simulation"));
                    let delay = &mut transition.delay;
                    // Bound, the delay keeps its law and takes the parameter as its mean.
                    bound_field(ui, "t-delay", &names, &mut symbols.delay, true, |ui| {
                        crate::simulate::delay_editor(ui, delay);
                    });
                    ui.end_row();
                    ui.label(tr("Channels")).on_hover_text(tr(
                        "How many firings may be in progress at once in the timed simulation",
                    ));
                    let channels = &mut transition.channels;
                    bound_field(
                        ui,
                        "t-channels",
                        &names,
                        &mut symbols.channels,
                        false,
                        |ui| {
                            crate::simulate::channels_editor(ui, channels);
                        },
                    );
                    ui.end_row();
                });
                properties_ui::group(ui, "transition", tr("Choice"), |ui| {
                    ui.label(tr("Priority"))
                        .on_hover_text(tr("Static priority: higher fires first in a conflict"));
                    let priority = &mut transition.priority;
                    bound_field(
                        ui,
                        "t-priority",
                        &names,
                        &mut symbols.priority,
                        false,
                        |ui| {
                            crate::tools_ui::number(ui, egui::DragValue::new(priority).speed(0.1));
                        },
                    );
                    ui.end_row();
                    ui.label(tr("Probability")).on_hover_text(tr(
                        "Chance of being chosen among enabled transitions of the same \
                         priority, as in PetriObjModelPaint. 1 is an equal share; others are \
                         taken in proportion.",
                    ));
                    let probability = &mut transition.probability;
                    bound_field(
                        ui,
                        "t-probability",
                        &names,
                        &mut symbols.probability,
                        false,
                        |ui| {
                            crate::tools_ui::number(
                                ui,
                                egui::DragValue::new(probability)
                                    .speed(0.01)
                                    .range(0.0..=1.0)
                                    .max_decimals(4),
                            );
                        },
                    );
                    ui.end_row();
                });
                if any {
                    crate::token_colours::transition_fields(ui, transition, &colours);
                }
                properties_ui::group(ui, "transition", tr("Look"), |ui| {
                    ui.label(tr("Label")).on_hover_text(tr(
                        "Where the name is drawn; auto avoids arcs and other nodes",
                    ));
                    view_label_picker(ui, view, &mut transition.label, &mut transition.layouts);
                    ui.end_row();
                    ui.label(tr("Orientation")).on_hover_text(tr(
                        "Standing or lying bar in this view (R turns the selected transition)",
                    ));
                    let was = transition.turn(view);
                    let mut turn = was;
                    ui.horizontal(|ui| {
                        ui.selectable_value(&mut turn, Orientation::Vertical, tr("Vertical"));
                        ui.selectable_value(&mut turn, Orientation::Horizontal, tr("Horizontal"));
                    });
                    if turn != was {
                        transition.set_turn(view, &made, turn);
                    }
                    ui.end_row();
                });
                self.node_position(ui, Node::Transition(id));
                self.node_arc_colors(ui, Node::Transition(id));
                ui.add_space(6.0);
                ui.button(tr("Delete transition")).clicked()
            }
            Selection::Arc(index) => {
                let mut delete_arc = false;
                let place = Node::Place(self.net.arcs[index].place)
                    .name(&self.net)
                    .to_owned();
                let transition = Node::Transition(self.net.arcs[index].transition)
                    .name(&self.net)
                    .to_owned();
                let kinds: Vec<&'static str> = self.registry.ids().collect();
                let names = self.symbol_names();
                let signed = self.net.arcs[index].direction == Direction::Input
                    && self
                        .registry
                        .get(&self.net.arcs[index].kind)
                        .is_some_and(|k| k.signed_weight());
                let arc = &mut self.net.arcs[index];
                let (from, to) = match arc.direction {
                    Direction::Input => (&place, &transition),
                    Direction::Output => (&transition, &place),
                };
                let back = ui.visuals().panel_fill;
                let shown_kind = arc.kind.clone();
                properties_ui::header(ui, tr("Arc"), &format!("{from} → {to}"), |p, r, ink| {
                    paint_arc(p, r, ink, &shown_kind, back);
                });
                self.bend_fields(ui);
                let arc = &mut self.net.arcs[index];
                properties_ui::group(ui, "arc", tr("Ends"), |ui| {
                    ui.label(tr("From"));
                    ui.label(from.as_str());
                    ui.end_row();
                    ui.label(tr("To"));
                    ui.label(to.as_str());
                    ui.end_row();
                });
                properties_ui::group(ui, "arc", tr("Tokens"), |ui| {
                    let before = arc.weight;
                    // With tokens of single colours there may be no plain ones.
                    let none = !arc.colours.of.is_empty();
                    let range = match (signed, none) {
                        (true, _) => i64::MIN..=i64::MAX,
                        (false, true) => 0..=i64::MAX,
                        (false, false) => 1..=i64::MAX,
                    };
                    ui.label(if none && arc.colours.any {
                        tr("Any colour")
                    } else if none {
                        tr("Plain tokens")
                    } else {
                        tr("Weight")
                    });
                    let weight = &mut arc.weight;
                    bound_field(
                        ui,
                        "arc-weight",
                        &names,
                        &mut arc.weight_symbol,
                        false,
                        |ui| {
                            crate::tools_ui::number(
                                ui,
                                egui::DragValue::new(weight).speed(0.1).range(range),
                            )
                            .on_hover_text(if signed {
                                tr("Adds weight × tokens to the transition's priority; \
                                 negative lowers it. Zero is skipped.")
                            } else {
                                tr("Tokens needed (and, for a standard arc, taken).")
                            });
                        },
                    );
                    // None of any colour, only those of the list.
                    arc.colours.any &= arc.weight != 0 || !none;
                    // Zero means nothing for a dynamic-priority arc: step over it.
                    if arc.weight == 0 && !none {
                        arc.weight = if before > 0 { -1 } else { 1 };
                    }
                    ui.end_row();
                    crate::token_colours::arc_fields(ui, arc, &colours, signed);
                    ui.label(tr("Kind"));
                    match arc.direction {
                        Direction::Input => {
                            crate::tools_ui::field(ui, |ui| {
                                crate::tools_ui::dropdown("selected-arc-kind")
                                    .selected_text(crate::i18n::kind(&arc.kind))
                                    .show_ui(ui, |ui| {
                                        for kind in kinds {
                                            if arc_kind_option(ui, arc.kind == kind, kind) {
                                                kind.clone_into(&mut arc.kind);
                                            }
                                        }
                                    });
                            });
                        }
                        Direction::Output => {
                            ui.add_enabled_ui(false, |ui| {
                                crate::tools_ui::field(ui, |ui| {
                                    crate::tools_ui::dropdown("selected-arc-kind")
                                        .selected_text(crate::i18n::kind("standard"))
                                        .show_ui(ui, |_| {});
                                });
                            })
                            .response
                            .on_disabled_hover_text(tr(
                                "An output arc (transition → place) only puts tokens, so it is \
                                 always standard. Inhibitor and dynamic-priority arcs read a \
                                 place before firing: reverse the arc to choose its kind.",
                            ));
                        }
                    }
                    ui.end_row();
                });
                self.arc_color(ui, &[index]);
                ui.add_space(6.0);
                // A kind that counts tokens needs a positive weight.
                let arc = &mut self.net.arcs[index];
                let signed_now = arc.direction == Direction::Input
                    && self
                        .registry
                        .get(&arc.kind)
                        .is_some_and(|k| k.signed_weight());
                if !signed_now {
                    arc.make_positive();
                }
                ui.horizontal(|ui| {
                    if ui
                        .button(tr("Reverse arc"))
                        .on_hover_text(tr(
                            "Turn place → transition into transition → place and back (R)",
                        ))
                        .clicked()
                    {
                        reverse = true;
                    }
                    if ui.button(tr("Delete arc")).clicked() {
                        delete_arc = true;
                    }
                });
                self.arc_line(ui, index);
                delete_arc
            }
        };
        if reverse && let Selection::Arc(index) = selection {
            if diagram::reverse(&mut self.net, index) {
                self.status = None;
            } else {
                self.info(tr("The reversed arc already exists."));
            }
        }
        if self.tab.is_some() {
            self.per_instance(ui, selection);
        }
        if delete {
            self.delete_selection();
        }
    }

    fn group_properties(&mut self, ui: &mut egui::Ui) {
        let count = |f: fn(&Selection) -> bool| self.selection.iter().filter(|s| f(s)).count();
        let places = count(|s| matches!(s, Selection::Node(Node::Place(_))));
        let transitions = count(|s| matches!(s, Selection::Node(Node::Transition(_))));
        let arcs = count(|s| matches!(s, Selection::Arc(_)));
        properties_ui::header(
            ui,
            tr("Selection"),
            &trf!(
                "{places} places, {transitions} transitions, {arcs} arcs",
                places,
                transitions,
                arcs
            ),
            paint_select,
        );
        ui.label(
            RichText::new(tr(
                "Drag one of them to move all. Ctrl+C copies, Ctrl+D duplicates.",
            ))
            .weak(),
        );
        if arcs > 0 {
            let arcs: Vec<usize> = (self.selection.iter())
                .filter_map(|s| match *s {
                    Selection::Arc(i) => Some(i),
                    _ => None,
                })
                .collect();
            self.arc_color(ui, &arcs);
            ui.add_space(6.0);
        }
        let links: Vec<PlaceId> = (self.selection.iter())
            .filter_map(|s| match *s {
                Selection::Link(p) => Some(p),
                _ => None,
            })
            .collect();
        self.link_color(ui, tr("Colour of links"), &links);
        ui.horizontal(|ui| {
            if transitions > 0 && ui.button(tr("Turn transitions")).clicked() {
                self.turn_selection();
            }
            if ui.button(tr("Delete selected")).clicked() {
                self.delete_selection();
            }
        });
        if places + transitions > 0
            && self.allows_objects()
            && ui
                .button(tr("Make Petri object"))
                .on_hover_text(tr("Put the selected nodes into a new object (Ctrl+G)"))
                .clicked()
        {
            self.make_object();
        }
        if transitions > 0
            && self.tab.is_none()
            && ui
                .button(tr("Find repeats"))
                .on_hover_text(crate::repeats_ui::find_hint())
                .clicked()
        {
            self.find_repeats();
        }
    }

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
        ui.label(
            RichText::new(tr(
                "Drag the arc to bend it; drag a bend to move it, click it to type its place, Del \
                 takes it out.",
            ))
            .weak(),
        );
    }
}
