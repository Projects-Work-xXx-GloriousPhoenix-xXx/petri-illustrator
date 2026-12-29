//! What of a template's node or arc each instance has of its own.

use crate::app::App;
use crate::diagram::{Node, Selection};
use crate::i18n::{tr, trf};
use crate::templates;
use eframe::egui;
use eframe::egui::RichText;
use petri_core::ParameterTarget;

impl App {
    /// Checkboxes marking the fields of the selected node or arc of the shown template as
    /// parameters, and a place as an input.
    pub(crate) fn per_instance(&mut self, ui: &mut egui::Ui, selection: Selection) {
        let Some(index) = self.tab else {
            return;
        };
        let role = |node: Node| match node {
            Node::Place(p) => self.net.places.get(p.0 as usize).and_then(|p| p.role),
            Node::Transition(t) => self.net.transitions.get(t.0 as usize).and_then(|t| t.role),
        };
        let mut targets: Vec<(&str, ParameterTarget)> = Vec::new();
        let mut input = None;
        // A node of an object in the template: its parameter reaches that object, and every
        // other instance of the same template in it; inputs are the template's own places.
        let home = match selection {
            Selection::Node(n) => n.object(&self.net),
            Selection::Arc(i) => self
                .net
                .arcs
                .get(i)
                .and_then(|a| Node::Transition(a.transition).object(&self.net)),
            Selection::Object(_) | Selection::Link(_) => None,
        };
        let objects = match home {
            Some(o) => {
                let kin = templates::kin(&self.net, o);
                if kin.is_empty() {
                    return;
                }
                kin
            }
            None => Vec::new(),
        };
        let reach = home.map(|o| {
            let object = &self.net.objects[o.0 as usize];
            match &object.template {
                Some(t) if objects.len() > 1 => trf!("every {t} in it", t),
                _ => object.name.clone(),
            }
        });
        match selection {
            Selection::Node(node @ Node::Transition(_)) => {
                let Some(r) = role(node) else { return };
                targets.push((tr("Delay"), ParameterTarget::Delay { transition: r }));
                targets.push((tr("Priority"), ParameterTarget::Priority { transition: r }));
                targets.push((tr("Channels"), ParameterTarget::Channels { transition: r }));
                targets.push((
                    tr("Probability"),
                    ParameterTarget::Probability { transition: r },
                ));
            }
            Selection::Node(node @ Node::Place(p)) => {
                let Some(r) = role(node) else { return };
                if self.net.places[p.0 as usize].reference.is_none() {
                    targets.push((tr("Initial tokens"), ParameterTarget::Tokens { place: r }));
                    if home.is_none() {
                        input = Some(r);
                    }
                }
            }
            Selection::Arc(i) => {
                let Some(arc) = self.net.arcs.get(i) else {
                    return;
                };
                let (Some(place), Some(transition)) = (
                    role(Node::Place(arc.place)),
                    role(Node::Transition(arc.transition)),
                ) else {
                    return;
                };
                targets.push((
                    tr("Weight"),
                    ParameterTarget::Weight {
                        place,
                        transition,
                        direction: arc.direction,
                    },
                ));
            }
            Selection::Object(_) | Selection::Link(_) => return,
        }
        // Roles are given once the edit is in the template: wait a frame for new nodes.
        let Some(document) = self.stash.as_mut() else {
            return;
        };
        let template = &mut document.templates[index];
        ui.separator();
        ui.label(RichText::new(tr("Per instance")).strong())
            .on_hover_text(tr(
                "A parameter: each instance may set its own value (in the instance's panel); the \
             value here is the default",
            ));
        if let Some(reach) = &reach {
            ui.label(
                RichText::new(trf!(
                    "A value of {name} that sets this in {reach}",
                    name = template.name,
                    reach
                ))
                .weak(),
            );
        }
        let mut changed = false;
        for (label, target) in targets {
            let mut on = templates::parameter_for(template, target, &objects).is_some();
            if crate::tools_ui::check(ui, &mut on, label).changed() {
                templates::set_parameter(template, target, &objects, on);
                changed = true;
            }
        }
        if let Some(r) = input {
            let mut on = template.inputs.contains(&r);
            if crate::tools_ui::check(ui, &mut on, tr("Input"))
                .on_hover_text(tr(
                    "Each instance connects this place to a place of another object (it is \
                     drawn dashed there), or keeps it as a place of its own",
                ))
                .changed()
            {
                if on {
                    template.inputs.push(r);
                    template.inputs.sort_unstable();
                } else {
                    template.inputs.retain(|&i| i != r);
                }
                changed = true;
            }
        }
        if changed {
            templates::derive_all(document);
        }
    }
}
