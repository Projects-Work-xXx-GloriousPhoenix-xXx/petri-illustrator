//! The templates panel, the tabs above the canvas, and the panels of templates and instances.

mod instance;
mod panel;
mod per_instance;
mod template;

#[cfg(test)]
mod free_spot_tests;
#[cfg(test)]
mod values_tests;

use crate::app::{App, Mode};
use crate::diagram::{Node, Selection};
use crate::i18n::{tr, trf};
use crate::{diagram, templates};
use eframe::egui;
use petri_core::{Net, ObjectId, PlaceId, Template, TransitionId};

/// What "From object" makes a template of.
#[derive(Clone, Copy)]
enum TemplateSource {
    /// A Petri object that is not an instance.
    Object(ObjectId),
    /// The selected nodes and objects, made one object first.
    Selection,
    /// With nothing selected: the nodes in no object, made one object first.
    Loose,
}

/// What keeps `template` from being a finished Petri object, as one sentence, or `None`.
pub(crate) fn unfinished(
    registry: &petri_core::ArcKindRegistry,
    template: &Template,
) -> Option<String> {
    let nodes = diagram::all_nodes(&template.net);
    let problems = diagram::unfinished(&template.net, registry, &nodes);
    (!problems.is_empty()).then(|| problems.join("; "))
}

/// A node's index as its id.
fn index_u32(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// What is dragged from the Templates panel: a template of the net, or of the library.
#[derive(Debug, Clone, Copy)]
pub(crate) enum TemplateDrag {
    Net(usize),
    Library(usize),
}

impl App {
    /// The template shown on the canvas.
    pub(crate) fn shown_template(&self) -> Option<&Template> {
        self.stash.as_ref()?.templates.get(self.tab?)
    }

    /// The templates of the whole net.
    pub(crate) fn all_templates(&self) -> &[Template] {
        match &self.stash {
            Some(net) => &net.templates,
            None => &self.net.templates,
        }
    }

    /// Whether `place` of the shown template is an input.
    pub(crate) fn is_input(&self, place: PlaceId) -> bool {
        let role = self.net.places.get(place.0 as usize).and_then(|p| p.role);
        self.shown_template()
            .is_some_and(|t| role.is_some_and(|r| t.inputs.contains(&r)))
    }

    /// Keeps template `i` of the net in the library, replacing one of the same name.
    fn save_to_library(&mut self, i: usize) {
        let document = self.document();
        let Some(template) = document.templates.get(i).cloned() else {
            return;
        };
        let name = template.name.clone();
        if let Some(problem) = unfinished(&self.registry, &template) {
            self.error(trf!(
                "{name} is not finished, so it is not kept: {problem}.",
                name,
                problem = crate::i18n::problem(&problem)
            ));
            return;
        }
        if self.keep_in_library(&name) {
            self.info(trf!("{name} updated in the library.", name));
        } else {
            self.info(trf!(
                "{name} kept in the library: it is there for every net now.",
                name
            ));
        }
    }

    /// Keeps template `name` of the net in the library, with the templates its instances are
    /// made of, for nets that lack them. Whether it replaced one there.
    pub(crate) fn keep_in_library(&mut self, name: &str) -> bool {
        let document = self.document();
        let mut names = templates::inner_templates(&document.templates, name);
        names.push(name.to_owned());
        let mut replaced = false;
        for t in names.iter().filter_map(|n| document.template(n)) {
            // The colours of tokens it uses go with it, for nets that lack them.
            let mut t = t.clone();
            t.net.add_missing_colours(&document.colours);
            replaced = match self.library.iter_mut().find(|s| s.name == t.name) {
                Some(stored) => {
                    *stored = t;
                    true
                }
                None => {
                    self.library.push(t);
                    false
                }
            };
        }
        replaced
    }

    /// Places an instance of a dragged template at `at`; a library template is first added to
    /// the net (or the net's template of the same name and content is used).
    pub(crate) fn place_dragged(&mut self, drag: TemplateDrag, at: egui::Pos2) {
        let index = match drag {
            TemplateDrag::Net(i) => i,
            TemplateDrag::Library(k) => {
                let Some(template) = self.library.get(k).cloned() else {
                    return;
                };
                // The templates it is made of, which the net lacks, come from the library too.
                let inner: Vec<Template> =
                    templates::inner_templates(&self.library, &template.name)
                        .iter()
                        .filter_map(|n| self.library.iter().find(|t| t.name == *n).cloned())
                        .collect();
                let mut index = 0;
                self.change_document(|net| {
                    for mut t in inner {
                        templates::bring_colours(net, &mut t);
                        if net.template(&t.name).is_none() {
                            net.templates.push(t);
                        }
                    }
                    let mut template = template;
                    templates::bring_colours(net, &mut template);
                    if let Some(i) = net.templates.iter().position(|t| *t == template) {
                        index = i;
                        return;
                    }
                    let base = template.name.clone();
                    let mut n = 2;
                    while net.template(&template.name).is_some() {
                        template.name = format!("{base} {n}");
                        n += 1;
                    }
                    template.net.name.clone_from(&template.name);
                    net.templates.push(template);
                    index = net.templates.len() - 1;
                });
                index
            }
        };
        self.place_instance_at(index, at);
    }

    fn new_template(&mut self) {
        let mut index = 0;
        self.change_document(|net| {
            let name = (1..)
                .map(|n| format!("Template {n}"))
                .find(|n| net.template(n).is_none())
                .unwrap_or_default();
            net.templates.push(Template {
                net: Net::new(name.clone()),
                name,
                ..Template::default()
            });
            index = net.templates.len() - 1;
        });
        self.open_tab(Some(index));
        self.info(tr("A new template: draw its places and transitions here."));
    }

    fn template_from_object(&mut self, o: ObjectId) {
        let nodes = diagram::object_nodes(&self.net, o);
        if let Some(problem) = self.unfinished_text(&nodes) {
            let name = self.net.objects[o.0 as usize].name.clone();
            self.error(trf!(
                "{name} is not a finished Petri object: {problem}.",
                name,
                problem = crate::i18n::problem(&problem)
            ));
            return;
        }
        let Some((index, carried)) = templates::from_object(&mut self.net, o) else {
            return;
        };
        self.synced = self.net.clone();
        let name = self.net.templates[index].name.clone();
        let mut text = trf!(
            "Template {name} made; {a} is its first instance.",
            name,
            a = self.net.objects[o.0 as usize].name
        );
        if carried.dropped_arcs > 0 {
            text.push_str(&trf!(" {dropped_arcs} arcs from its places to other objects' transitions are not part of it: a template holds only its own arcs.", dropped_arcs = carried.dropped_arcs));
        }
        self.info(text);
    }

    /// What "From object" would make a template of, if anything.
    fn template_source(&self) -> Option<TemplateSource> {
        if self.tab.is_some() || self.mode != Mode::Edit {
            return None;
        }
        let net = &self.net;
        // Not a node or an object inside an instance: those follow their template.
        let free = |o: Option<ObjectId>| {
            o.is_none_or(|o| {
                net.objects
                    .get(o.0 as usize)
                    .is_some_and(|x| x.template.is_none())
                    && !templates::inside_instance(net, o)
            })
        };
        match self.selection.as_slice() {
            [] => {
                let places = net.places.iter().map(|p| p.object);
                let transitions = net.transitions.iter().map(|t| t.object);
                places
                    .chain(transitions)
                    .any(|o| o.is_none())
                    .then_some(TemplateSource::Loose)
            }
            [Selection::Object(o)] => free(Some(*o)).then_some(TemplateSource::Object(*o)),
            items => {
                let mut any = false;
                for item in items {
                    match *item {
                        Selection::Node(n) if n.exists(net) => {
                            if !free(n.object(net)) {
                                return None;
                            }
                            any = true;
                        }
                        Selection::Object(o) => {
                            if (o.0 as usize) >= net.objects.len()
                                || templates::inside_instance(net, o)
                            {
                                return None;
                            }
                            any = true;
                        }
                        _ => {}
                    }
                }
                any.then_some(TemplateSource::Selection)
            }
        }
    }

    /// Makes a template of `source`: the object as it is, or a new object of the selection or
    /// of the loose nodes first.
    fn template_from(&mut self, source: TemplateSource) {
        let object = match source {
            TemplateSource::Object(o) => o,
            TemplateSource::Selection | TemplateSource::Loose => {
                let loose: Vec<Selection> = if matches!(source, TemplateSource::Loose) {
                    let net = &self.net;
                    let places = (0..net.places.len())
                        .filter(|&i| net.places[i].object.is_none())
                        .map(|i| Selection::Node(Node::Place(PlaceId(index_u32(i)))));
                    let transitions = (0..net.transitions.len())
                        .filter(|&i| net.transitions[i].object.is_none())
                        .map(|i| Selection::Node(Node::Transition(TransitionId(index_u32(i)))));
                    places.chain(transitions).collect()
                } else {
                    Vec::new()
                };
                let before = self.selection.clone();
                if matches!(source, TemplateSource::Loose) {
                    self.selection = loose;
                }
                self.make_object();
                match self.selection.as_slice() {
                    [Selection::Object(o)] => *o,
                    _ => {
                        // Not finished: make_object said why; the selection stays as it was.
                        self.selection = before;
                        return;
                    }
                }
            }
        };
        self.template_from_object(object);
    }

    /// Deletes template `index` (closing its tab, or any other, first); its instances stay, as
    /// plain objects.
    fn delete_template(&mut self, index: usize) {
        self.open_tab(None);
        let Some(template) = self.net.templates.get(index) else {
            return;
        };
        let name = template.name.clone();
        let kept = templates::how_many(&self.net, &name);
        templates::remove_template(&mut self.net, index);
        self.selection.clear();
        self.synced = self.net.clone();
        self.info(if kept == 0 {
            trf!("Deleted template {name} (Ctrl+Z brings it back).", name)
        } else {
            trf!("Deleted template {name}; its {kept} instances stay, as plain objects (Ctrl+Z brings it back).", name, kept)
        });
    }

    /// Renames a parameter, and the instances' values with it.
    fn rename_parameter(&mut self, template: usize, parameter: usize, name: String) {
        let Some(document) = self.stash.as_mut() else {
            return;
        };
        let t = &mut document.templates[template];
        if name.trim().is_empty() || t.parameters.iter().any(|p| p.name == name) {
            return;
        }
        let old = std::mem::replace(&mut t.parameters[parameter].name, name.clone());
        let template_name = t.name.clone();
        for o in templates::instances(document, &template_name) {
            let object = &mut document.objects[o.0 as usize];
            for bound in &mut object.copy_symbols {
                if let Some(symbol) = bound.remove(&old) {
                    bound.insert(name.clone(), symbol);
                }
            }
            for values in std::iter::once(&mut object.values).chain(&mut object.copies) {
                if let Some(v) = values.remove(&old) {
                    values.insert(name.clone(), v);
                }
            }
        }
    }

    /// Where the net's view is centred, while a template is shown.
    fn net_view_center(&self) -> Option<egui::Pos2> {
        // The canvas centre was last measured with the template's view: map it through the
        // net's view instead.
        let view = self.net_view?;
        let center = self.canvas_center?;
        let screen = self.view.pan + center.to_vec2() * self.view.zoom;
        Some(((screen - view.pan) / view.zoom).to_pos2())
    }

    /// Adds an instance of template `index` on the net, centred at `at`, and selects it.
    pub(crate) fn place_instance_at(&mut self, index: usize, at: egui::Pos2) {
        if self.mode != Mode::Edit {
            return;
        }
        if let Some(template) = self.document().templates.get(index)
            && let Some(problem) = unfinished(&self.registry, template)
        {
            let name = template.name.clone();
            self.error(trf!("{name} is not finished, so it has no instances yet: {problem}. Open it and finish it first.", name, problem = crate::i18n::problem(&problem)));
            return;
        }
        if let Some(tab) = self.tab {
            self.place_in_template(tab, index, at);
            return;
        }
        if let Some(o) = templates::place_instance(&mut self.net, index, at) {
            self.synced = self.net.clone();
            self.select(Some(Selection::Object(o)));
            let name = self.net.objects[o.0 as usize].name.clone();
            self.info(trf!("{name} placed. Drag its name to move it. Connect its inputs (dashed) in its panel, or by a line from a dashed place to a place.", name));
        }
    }

    /// Places an instance of template `index` in the net of template `tab`, shown on the canvas,
    /// unless that would put a template inside itself.
    fn place_in_template(&mut self, tab: usize, index: usize, at: egui::Pos2) {
        let document = self.document();
        let (Some(outer), Some(inner)) = (
            document.templates.get(tab).map(|t| t.name.clone()),
            document.templates.get(index).map(|t| t.name.clone()),
        ) else {
            return;
        };
        if templates::depends_on(&document, &inner, &outer) {
            self.error(trf!(
                "{inner} cannot go into {outer}: a template would lie inside itself.",
                inner,
                outer
            ));
            return;
        }
        // The template's net knows the other templates while the instance is made.
        self.net.templates = document.templates;
        let placed = templates::place_instance(&mut self.net, index, at);
        self.net.templates.clear();
        if let Some(o) = placed {
            self.select(Some(Selection::Object(o)));
            let name = self.net.objects[o.0 as usize].name.clone();
            self.info(trf!(
                "{name} placed in {outer}: its instances now hold one too.",
                name,
                outer
            ));
        }
    }
}
