//! The properties panel of several things selected together.

use super::App;
use crate::diagram::{Node, Selection};
use crate::i18n::{tr, trf};
use crate::tools_ui::paint_select;
use crate::{properties_ui, templates};
use eframe::egui;
use eframe::egui::RichText;
use petri_core::{ObjectId, PlaceId, View};

/// What making one object ×N does.
fn merge_hint() -> &'static str {
    tr(
        "One object with as many copies, which works as these do: the values and the outside \
        places they differ in become those of its copies.",
    )
}

impl App {
    pub(super) fn group_properties(&mut self, ui: &mut egui::Ui) {
        let count = |f: fn(&Selection) -> bool| self.selection.iter().filter(|s| f(s)).count();
        let places = count(|s| matches!(s, Selection::Node(Node::Place(_))));
        let transitions = count(|s| matches!(s, Selection::Node(Node::Transition(_))));
        let arcs = count(|s| matches!(s, Selection::Arc(_)));
        let objects = self.objects_selected().len();
        let can_draw = self.can_draw();
        let what = if objects > 0 && places + transitions + arcs == 0 {
            trf!("{o} objects", o = objects)
        } else {
            trf!(
                "{places} places, {transitions} transitions, {arcs} arcs",
                places,
                transitions,
                arcs
            )
        };
        properties_ui::header(ui, tr("Selection"), &what, paint_select);
        ui.label(
            RichText::new(if can_draw {
                tr("Drag one of them to move all. Ctrl+C copies, Ctrl+D duplicates.")
            } else {
                tr("Drag one of them to move all.")
            })
            .weak(),
        );
        let nodes: Vec<Node> = (self.selection.iter())
            .filter_map(|s| match *s {
                Selection::Node(n) => Some(n),
                _ => None,
            })
            .collect();
        self.node_color(ui, &nodes);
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
            if can_draw && ui.button(tr("Delete selected")).clicked() {
                self.delete_selection();
            }
        });
        if places + transitions > 0
            && self.no_objects_here().is_none()
            && ui
                .button(tr("Make Petri object"))
                .on_hover_text(tr("Put the selected nodes into a new object (Ctrl+G)"))
                .clicked()
        {
            self.make_object();
        }
        self.merge_button(ui);
        if transitions > 0
            && self.tab.is_none()
            && can_draw
            && ui
                .button(tr("Find repeats"))
                .on_hover_text(crate::repeats_ui::find_hint())
                .clicked()
        {
            self.find_repeats();
        }
    }

    /// The objects selected, if nothing else is but what is in them.
    fn objects_selected(&self) -> Vec<ObjectId> {
        let mut objects: Vec<ObjectId> = (self.selection.iter())
            .filter_map(|s| match *s {
                Selection::Object(o) => Some(o),
                _ => None,
            })
            .collect();
        objects.sort_unstable();
        objects
    }

    /// The button that makes the instances selected one object ×N.
    fn merge_button(&mut self, ui: &mut egui::Ui) {
        let objects = self.objects_selected();
        if objects.len() < 2 || self.net.view != View::Objects {
            return;
        }
        let why = templates::why_not_merged(&self.net, &objects);
        let button = ui.add_enabled(why.is_none(), egui::Button::new(tr("Merge into one ×N")));
        let button = button.on_hover_text(merge_hint());
        let clicked = match why {
            Some(why) => button.on_disabled_hover_text(why).clicked(),
            None => button.clicked(),
        };
        if clicked {
            self.merge_objects();
        }
    }

    /// Makes the instances selected one object ×N.
    pub(crate) fn merge_objects(&mut self) {
        let objects = self.objects_selected();
        match templates::merge(&mut self.net, &objects) {
            Ok(object) => {
                self.view_changed();
                self.selection = vec![Selection::Object(object)];
                let count = self.net.objects[object.0 as usize].count;
                self.info(trf!(
                    "One object ×{count} now. The net works as before.",
                    count
                ));
            }
            Err(why) => self.info(why),
        }
    }
}
