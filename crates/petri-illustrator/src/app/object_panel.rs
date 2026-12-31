//! The properties panel of Petri objects and the links between them.

use super::App;
use super::pickers::{object_names, object_picker, view_label_picker};
use crate::diagram::{Node, Selection};
use crate::i18n::{tr, trf};
use crate::symbols_ui::bound_field;
use crate::tools_ui::{paint_object, paint_place};
use crate::{diagram, properties_ui};
use eframe::egui;
use eframe::egui::RichText;
use petri_core::{ObjectId, PlaceId};

/// The most copies of an object the panel gives (see [`petri_core::PetriObject::count`]).
const MOST_COPIES: u32 = 10_000;

/// What the mark of a place shared by the copies means.
pub(crate) fn shared_hint() -> &'static str {
    tr("One place for all the copies of an object ×N (a common \
    buffer, a common counter). Without it each copy has such a place of its own")
}

impl App {
    /// The priorities of all objects in one list, to set them against each other.
    pub(super) fn object_priorities(&mut self, ui: &mut egui::Ui) {
        if self.net.objects.is_empty() {
            return;
        }
        let names = object_names(&self.net);
        crate::tools_ui::section(tr("Object priorities")).show(ui, |ui| {
            ui.label(
                RichText::new(tr(
                    "Of objects competing for a token the one with the higher priority goes \
                     first; between equal ones the transitions' own priorities decide.",
                ))
                .weak(),
            );
            egui::Grid::new("object-priorities")
                .num_columns(2)
                .show(ui, |ui| {
                    for (object, name) in self.net.objects.iter_mut().zip(names) {
                        ui.label(name);
                        crate::tools_ui::number(
                            ui,
                            0.0,
                            egui::DragValue::new(&mut object.priority).speed(0.1),
                        );
                        ui.end_row();
                    }
                });
        });
    }

    /// The panel of a link's line.
    pub(super) fn link_properties(&mut self, ui: &mut egui::Ui, reference: PlaceId) {
        let Some(end) = self.net.link_end(reference) else {
            return;
        };
        let target = self.net.resolve(reference);
        let from = self.net.qualified_place_name(reference);
        properties_ui::header(ui, tr("Link"), &from, paint_place);
        self.bend_fields(ui);
        let mut to = end;
        // Every other place standing for the same one, and that place.
        let choices: Vec<(PlaceId, String)> = (0..self.net.places.len())
            .map(diagram::place_id)
            .filter(|&p| p != reference && self.net.resolve(p) == target)
            .map(|p| (p, self.net.qualified_place_name(p)))
            .collect();
        properties_ui::group(ui, "link", tr("General"), |ui| {
            ui.label(tr("Goes to")).on_hover_text(tr(
                "All these places are one place with one marking: choose which of them the line \
                 is drawn to. You can also drag the line's end there",
            ));
            crate::tools_ui::field(ui, |ui| {
                crate::tools_ui::dropdown("link-end")
                    .selected_text(self.net.qualified_place_name(end))
                    .show_ui(ui, |ui| {
                        for (p, name) in &choices {
                            ui.selectable_value(&mut to, *p, name);
                        }
                    });
            });
            ui.end_row();
        });
        if to != end
            && let Some(changed) = self.net.draw_link(reference, to)
        {
            self.select(Some(Selection::Link(changed)));
            return;
        }
        let can_draw = self.can_draw();
        let may_unlink = self.may_unlink(reference);
        let mut delete = false;
        let view = self.net.view;
        self.link_color(ui, tr("Colour"), &[reference]);
        self.bend_list(ui, Selection::Link(reference));
        let route = self.net.places[reference.0 as usize].line.route_mut(view);
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if (ui.add_enabled(!route.bends.is_empty(), egui::Button::new(tr("Straighten"))))
                .on_hover_text(tr("Take out all bends"))
                .clicked()
            {
                route.bends.clear();
            }
            let placed = route.from.is_some() || route.to.is_some();
            if (ui.add_enabled(placed, egui::Button::new(tr("Reset ends"))))
                .on_hover_text(tr("Let the program choose where the line leaves the boxes"))
                .clicked()
            {
                (route.from, route.to) = (None, None);
                route.beside = [false; 2];
            }
            delete = can_draw
                && (ui.add_enabled(may_unlink, egui::Button::new(tr("Delete link"))))
                .on_hover_text(tr(
                    "The two places are no longer one: the reference place becomes a place of its \
                     own, without tokens",
                ))
                .on_disabled_hover_text(tr("This link is made in the template: delete it there"))
                .clicked();
        });
        if delete {
            self.delete_selection();
            return;
        }
        ui.label(
            RichText::new(tr(
                "Drag the line to bend it; drag a bend to move it, double-click it to take it \
                 out. Drag an end along a folded object's box to give the line an output of its \
                 own.",
            ))
            .weak(),
        );
    }

    /// The panel of a reference place. Returns whether to delete it.
    pub(super) fn reference_properties(&mut self, ui: &mut egui::Ui, id: PlaceId) -> bool {
        let original = self.net.resolve(id);
        let objects = object_names(&self.net);
        let net = &self.net;
        let mut targets: Vec<(PlaceId, bool, String)> = Vec::new();
        for p in (0..net.places.len()).map(diagram::place_id) {
            if net.places[p.0 as usize].reference.is_some() {
                continue;
            }
            let next = net.next_copy_between(id, p).is_some();
            if next {
                targets.push((p, true, crate::copies_ui::next_copy_name(net, p)));
            }
            if !next || Node::Place(p).object(net) != Node::Place(id).object(net) {
                targets.push((p, false, net.qualified_place_name(p)));
            }
        }
        let next = net.next_copy_of(id).is_some();
        let original_name = if next {
            crate::copies_ui::next_copy_name(net, original)
        } else {
            net.qualified_place_name(original)
        };
        let shown = self.net.place_name(id).to_owned();
        let its_name = self.net.place_name(original).to_owned();
        properties_ui::header(ui, tr("Reference place"), &shown, paint_place);
        let (view, can_draw) = (self.net.view, self.can_draw());
        let place = &mut self.net.places[id.0 as usize];
        properties_ui::group(ui, "reference-place", tr("General"), |ui| {
            ui.label(tr("Name")).on_hover_text(tr(
                "What it is called in its object. Leave it empty to call it as the place it \
                 stands for",
            ));
            crate::tools_ui::field(ui, |ui| {
                ui.add(egui::TextEdit::singleline(&mut place.name).hint_text(its_name.as_str()))
            });
            ui.end_row();
            if !can_draw {
                return;
            }
            ui.label(tr("Stands for")).on_hover_text(tr(
                "It shares the tokens of this place. In an instance of a template, each instance \
                 keeps its own choice of an outside place",
            ));
            crate::tools_ui::field(ui, |ui| {
                crate::tools_ui::dropdown("reference-original")
                    .selected_text(original_name)
                    .show_ui(ui, |ui| {
                        for (p, of_next, name) in &targets {
                            let now = place.reference == Some(*p) && next == *of_next;
                            if ui.selectable_label(now, name).clicked() && !now {
                                place.reference = Some(*p);
                                place.next_copy = *of_next;
                                place.line = place.line.redrawn(None);
                            }
                        }
                    });
            });
            ui.end_row();
            ui.label(tr("Object"));
            object_picker(ui, "reference-object", &objects, &mut place.object);
            ui.end_row();
        });
        properties_ui::group(ui, "reference-place", tr("Look"), |ui| {
            ui.label(tr("Label")).on_hover_text(tr(
                "Where the name is drawn; auto avoids arcs and other nodes",
            ));
            view_label_picker(ui, view, &mut place.label, &mut place.layouts);
            ui.end_row();
        });
        self.node_color(ui, &[Node::Place(id)]);
        self.node_arc_colors(ui, Node::Place(id));
        self.node_link_colors(ui, id);
        ui.label(
            RichText::new(tr(
                "Its tokens are those of the place it stands for: change them there.",
            ))
            .weak(),
        );
        let mut delete = false;
        ui.horizontal(|ui| {
            if ui.button(tr("Select the place")).clicked() {
                self.select(Some(Selection::Node(Node::Place(original))));
            }
            delete = can_draw && ui.button(tr("Delete reference")).clicked();
        });
        delete
    }

    /// A button that adds a reference to `place` in another object.
    pub(super) fn reference_maker(&mut self, ui: &mut egui::Ui, place: PlaceId) {
        let own = self.net.places[place.0 as usize].object;
        let others: Vec<(ObjectId, String)> = self
            .net
            .objects
            .iter()
            .enumerate()
            .map(|(i, o)| {
                (
                    ObjectId(u32::try_from(i).unwrap_or(u32::MAX)),
                    o.name.clone(),
                )
            })
            .filter(|(o, _)| Some(*o) != own)
            .collect();
        if others.is_empty() {
            return;
        }
        let mut chosen = None;
        ui.horizontal(|ui| {
            ui.label(tr("Use in")).on_hover_text(tr(
                "Adds a reference place to that object: it shares this place's tokens",
            ));
            crate::tools_ui::field(ui, |ui| {
                crate::tools_ui::dropdown("reference-target")
                    .selected_text(tr("another object"))
                    .show_ui(ui, |ui| {
                        for (o, name) in &others {
                            if ui.selectable_label(false, name).clicked() {
                                chosen = Some(*o);
                            }
                        }
                    });
            });
        });
        if let Some(object) = chosen {
            let reference = diagram::add_reference(&mut self.net, place, Some(object));
            self.select(Some(Selection::Node(Node::Place(reference))));
            self.info(tr(
                "Reference place added: drag it where it belongs and draw its arcs.",
            ));
        }
    }

    /// The panel of a Petri object. Returns whether to delete it with its nodes.
    pub(super) fn object_properties(&mut self, ui: &mut egui::Ui, o: ObjectId) -> bool {
        let members = diagram::members(&self.net, o);
        let inner = self.net.children(Some(o)).len();
        let mut parent = self.net.objects[o.0 as usize].parent;
        // It may lie in any object not inside it.
        let choices: Vec<(ObjectId, String)> = object_names(&self.net)
            .into_iter()
            .enumerate()
            .map(|(i, name)| (ObjectId(u32::try_from(i).unwrap_or(u32::MAX)), name))
            .filter(|&(id, _)| !self.net.within(id, o))
            .collect();
        let mut reset_size = false;
        let can_draw = self.can_draw();
        let names = self.symbol_names();
        let object = &mut self.net.objects[o.0 as usize];
        properties_ui::header(ui, tr("Petri object"), &object.name, paint_object);
        properties_ui::group(ui, "petri-object", tr("General"), |ui| {
            ui.label(tr("Name"));
            crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut object.name));
            ui.end_row();
            if can_draw {
                ui.label(tr("Inside")).on_hover_text(tr(
                    "The object it lies in. Nesting groups objects; it does not change the firing \
                     rules: each object keeps its own priority",
                ));
                parent_picker(ui, &choices, &mut parent);
                ui.end_row();
            }
            ui.label(tr("Count")).on_hover_text(tr(
                "How many of this object there are. A run has as many copies of it, each with \
                 its own tokens and random delays",
            ));
            let count = &mut object.count;
            let binding = &mut object.count_symbol;
            bound_field(ui, "object-count", &names, binding, false, |ui| {
                let field = egui::DragValue::new(count).speed(0.1);
                crate::tools_ui::number(ui, 1.0, field.range(1..=MOST_COPIES));
            });
            ui.end_row();
        });
        if object.count > 1 {
            self.copies_section(ui, o);
        }
        let object = &mut self.net.objects[o.0 as usize];
        properties_ui::group(ui, "petri-object", tr("Choice"), |ui| {
            ui.label(tr("Priority")).on_hover_text(tr(
                "When transitions of different objects compete for a token, the object with the \
                 higher priority goes first; then the transitions' own priorities decide",
            ));
            crate::tools_ui::number(
                ui,
                0.0,
                egui::DragValue::new(&mut object.priority).speed(0.1),
            );
            ui.end_row();
        });
        properties_ui::group(ui, "petri-object", tr("Look"), |ui| {
            ui.label(tr("Folded"))
                .on_hover_text(tr("Draw it as one box (double-click its name to switch)"));
            crate::tools_ui::check(ui, &mut object.collapsed, "");
            ui.end_row();
            if object.collapsed {
                ui.label(tr("Box size")).on_hover_text(tr(
                    "Drag an edge or a corner of the selected box to stretch it. It gets no \
                     smaller than the names of its ports need",
                ));
                let own = object.folded_size.is_some();
                reset_size = (ui.add_enabled(own, egui::Button::new(tr("Automatic"))))
                    .on_hover_text(tr("Let the program choose the size of the box"))
                    .clicked();
                ui.end_row();
            }
        });
        self.net.objects[o.0 as usize].parent = parent;
        if reset_size {
            crate::links::reset_size(&mut self.net, o);
        }
        self.template_section(ui, o);
        let places = members
            .iter()
            .filter(|n| matches!(n, Node::Place(_)))
            .count();
        let inner = match inner {
            0 => String::new(),
            1 => tr(", 1 object inside").to_owned(),
            n => trf!(", {n} objects inside", n),
        };
        ui.label(
            RichText::new(trf!(
                "{places} places, {a} transitions{inner}",
                places,
                a = members.len() - places,
                inner
            ))
            .weak(),
        );
        let mut delete = false;
        if !can_draw {
            return false;
        }
        ui.horizontal(|ui| {
            if ui
                .button(tr("Duplicate"))
                .on_hover_text(tr(
                    "A copy beside it; references to other objects' places stay",
                ))
                .clicked()
                && let Some(copy) =
                    diagram::duplicate_object(&mut self.net, o, egui::Vec2::new(0.0, 0.0))
            {
                self.place_copy_beside(&[o], copy);
                self.select(Some(Selection::Object(copy)));
            }
            if ui
                .button(tr("Ungroup"))
                .on_hover_text(tr(
                    "Remove the object but keep its nodes and the objects inside it, now in the \
                     object around it",
                ))
                .clicked()
            {
                let _ = self.net.remove_object(o);
                self.select(None);
            }
            delete = ui
                .button(tr("Delete"))
                .on_hover_text(tr(
                    "Delete the object with its nodes and the objects inside it",
                ))
                .clicked();
        });
        delete
    }

    /// Moves the nodes of object `copy`, lying on the first of `above`, below the lowest of
    /// `above`.
    fn place_copy_beside(&mut self, above: &[ObjectId], copy: ObjectId) {
        let frames = diagram::frames(&self.net);
        let Some(first) = above
            .first()
            .and_then(|o| frames.iter().find(|f| f.object == *o))
        else {
            return;
        };
        let bottom = frames
            .iter()
            .filter(|f| above.contains(&f.object) && f.object != copy)
            .map(|f| f.rect.max.y)
            .fold(first.rect.max.y, f32::max);
        let shift = bottom - first.rect.min.y + diagram::FRAME_TITLE + 20.0;
        let shift = egui::Vec2::new(0.0, (shift / 10.0).round() * 10.0);
        for node in diagram::members(&self.net, copy) {
            let p = node.position(&self.net);
            node.set_position(&mut self.net, p + shift);
        }
    }
}

/// Choice of the object an object lies in: none, or one of `choices`.
fn parent_picker(ui: &mut egui::Ui, choices: &[(ObjectId, String)], value: &mut Option<ObjectId>) {
    let top = tr("none (top level)");
    let current = value
        .and_then(|p| choices.iter().find(|(id, _)| *id == p))
        .map_or(top, |(_, name)| name.as_str());
    crate::tools_ui::field(ui, |ui| {
        crate::tools_ui::dropdown("object-parent")
            .selected_text(current)
            .show_ui(ui, |ui| {
                ui.selectable_value(value, None, top);
                for (id, name) in choices {
                    ui.selectable_value(value, Some(*id), name);
                }
            });
    });
}
