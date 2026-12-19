//! The templates panel, the tabs above the canvas, and the panels of templates and instances.

use eframe::egui::{self, RichText};
use petri_core::{Direction, Net, ObjectId, ParameterTarget, ParameterValue, PlaceId, Template};

use crate::app::{App, Mode};
use crate::diagram::{self, Node, Selection};
use crate::templates;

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
    fn all_templates(&self) -> &[Template] {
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

    pub(crate) fn templates_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Templates");
        let editing = self.mode == Mode::Edit;
        let names: Vec<(String, usize)> = {
            let document = self.stash.as_ref().unwrap_or(&self.net);
            document
                .templates
                .iter()
                .map(|t| {
                    (
                        t.name.clone(),
                        templates::instances(document, &t.name).len(),
                    )
                })
                .collect()
        };
        if names.is_empty() {
            ui.label(
                RichText::new(
                    "None yet. A template is a pattern of a Petri object: its instances follow \
                     it, each with its own name, priority and parameter values.",
                )
                .weak(),
            );
        }
        for (i, (name, count)) in names.iter().enumerate() {
            let open = self.tab == Some(i);
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(editing, egui::Button::new("＋"))
                    .on_hover_text("Place an instance in the middle of the net")
                    .clicked()
                {
                    let at = if self.tab.is_none() {
                        self.canvas_center
                    } else {
                        self.net_view_center()
                    };
                    self.open_tab(None);
                    self.place_instance_at(i, at.unwrap_or(egui::Pos2::ZERO));
                }
                // Drag the name onto the net for an instance there.
                let id = egui::Id::unique(("template-drag", i));
                let response = ui
                    .dnd_drag_source(id, TemplateDrag::Net(i), |ui| {
                        ui.add(egui::Button::selectable(open, format!("{name}  ({count})")))
                    })
                    .inner;
                let response = response.on_hover_text(format!(
                    "{count} instances. Drag onto the net for a new instance there; click to \
                     open the template in its tab and edit it"
                ));
                if response.clicked() && editing {
                    self.open_tab(if open { None } else { Some(i) });
                }
                let stored = self.library.iter().any(|t| t.name == *name);
                if shelf_button(ui)
                    .on_hover_text(if stored {
                        "Update it in the library, for other nets"
                    } else {
                        "Keep it in the library, for other nets"
                    })
                    .clicked()
                {
                    self.save_to_library(i);
                }
            });
        }
        if !names.is_empty() {
            ui.label(
                RichText::new("＋ or drag a template onto the net to add an instance.").weak(),
            );
        }
        ui.add_enabled_ui(editing, |ui| {
            if ui
                .button("New template")
                .on_hover_text("An empty template, opened for editing")
                .clicked()
            {
                self.new_template();
            }
            let object = match self.selection.as_slice() {
                [Selection::Object(o)] if self.tab.is_none() => Some(*o),
                _ => None,
            };
            let plain = object.filter(|&o| {
                self.net
                    .objects
                    .get(o.0 as usize)
                    .is_some_and(|x| x.template.is_none())
                    && !templates::inside_instance(&self.net, o)
            });
            if ui
                .add_enabled(plain.is_some(), egui::Button::new("From object"))
                .on_hover_text(
                    "A template made of the selected Petri object, which becomes its first \
                     instance. Places of other objects it uses become inputs",
                )
                .on_disabled_hover_text("Select a Petri object that is not an instance")
                .clicked()
                && let Some(o) = plain
            {
                self.template_from_object(o);
            }
        });
        self.library_section(ui, editing);
    }

    /// The library: templates kept between sessions, for any net.
    fn library_section(&mut self, ui: &mut egui::Ui, editing: bool) {
        ui.separator();
        ui.heading("Library").on_hover_text(
            "Templates kept on this computer for any net. The bookmark button beside a template of \
             the net keeps it here",
        );
        if self.library.is_empty() {
            ui.label(
                RichText::new("Empty. The bookmark button beside a template keeps it here.").weak(),
            );
            return;
        }
        let names: Vec<String> = self.library.iter().map(|t| t.name.clone()).collect();
        let mut remove = None;
        for (k, name) in names.iter().enumerate() {
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(editing, egui::Button::new("＋"))
                    .on_hover_text("Place an instance in the middle of the net")
                    .clicked()
                {
                    let at = if self.tab.is_none() {
                        self.canvas_center
                    } else {
                        self.net_view_center()
                    };
                    self.place_dragged(TemplateDrag::Library(k), at.unwrap_or(egui::Pos2::ZERO));
                }
                let id = egui::Id::unique(("library-drag", k));
                ui.dnd_drag_source(id, TemplateDrag::Library(k), |ui| {
                    ui.add(egui::Button::selectable(false, name.as_str()))
                })
                .inner
                .on_hover_text("Drag onto the net for an instance there");
                if ui
                    .small_button("✕")
                    .on_hover_text("Remove it from the library (nets using it keep their copy)")
                    .clicked()
                {
                    remove = Some(k);
                }
            });
        }
        if let Some(k) = remove {
            let name = self.library.remove(k).name;
            self.info(format!("{name} removed from the library."));
        }
    }

    /// Keeps template `i` of the net in the library, replacing one of the same name.
    fn save_to_library(&mut self, i: usize) {
        let document = self.document();
        let Some(template) = document.templates.get(i).cloned() else {
            return;
        };
        let name = template.name.clone();
        // The templates its instances are made of go along, for nets that lack them.
        for inner in templates::inner_templates(&document.templates, &name) {
            if let Some(t) = document.template(&inner).cloned() {
                match self.library.iter_mut().find(|s| s.name == inner) {
                    Some(stored) => *stored = t,
                    None => self.library.push(t),
                }
            }
        }
        if let Some(stored) = self.library.iter_mut().find(|t| t.name == name) {
            *stored = template;
            self.info(format!("{name} updated in the library."));
        } else {
            self.library.push(template);
            self.info(format!(
                "{name} kept in the library: it is there for every net now."
            ));
        }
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
                    for t in inner {
                        if net.template(&t.name).is_none() {
                            net.templates.push(t);
                        }
                    }
                    if let Some(i) = net.templates.iter().position(|t| *t == template) {
                        index = i;
                        return;
                    }
                    let mut template = template;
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
        self.info("A new template: draw its places and transitions here.");
    }

    fn template_from_object(&mut self, o: ObjectId) {
        let Some((index, carried)) = templates::from_object(&mut self.net, o) else {
            return;
        };
        self.synced = self.net.clone();
        let name = self.net.templates[index].name.clone();
        let mut text = format!(
            "Template {name} made; {} is its first instance.",
            self.net.objects[o.0 as usize].name
        );
        if carried.dropped_arcs > 0 {
            text.push_str(&format!(
                " {} arcs from its places to other objects' transitions are not part of it: \
                 a template holds only its own arcs.",
                carried.dropped_arcs
            ));
        }
        self.info(text);
    }

    pub(crate) fn tabs(&mut self, ui: &mut egui::Ui) {
        let names: Vec<String> = self
            .all_templates()
            .iter()
            .map(|t| t.name.clone())
            .collect();
        ui.horizontal(|ui| {
            if ui.selectable_label(self.tab.is_none(), "Net").clicked() {
                self.open_tab(None);
            }
            for (i, name) in names.iter().enumerate() {
                let open = self.tab == Some(i);
                let response = ui.selectable_label(open, format!("Template: {name}"));
                if response.clicked() && self.mode == Mode::Edit {
                    self.open_tab(Some(i));
                }
            }
        });
    }

    /// The top of the properties panel while a template is shown.
    pub(crate) fn template_header(&mut self, ui: &mut egui::Ui) {
        let Some(index) = self.tab else {
            return;
        };
        let Some(template) = self.shown_template().cloned() else {
            return;
        };
        ui.heading("Template");
        let mut name = template.name.clone();
        ui.horizontal(|ui| {
            ui.label("Name");
            ui.text_edit_singleline(&mut name);
        });
        if name != template.name
            && let Some(document) = self.stash.as_mut()
        {
            templates::rename_template(document, index, &name);
            self.net.name = document.templates[index].net.name.clone();
            self.synced = self.net.clone();
        }
        let document = self.stash.as_ref().unwrap_or(&self.net);
        let instances: Vec<&str> = templates::instances(document, &template.name)
            .into_iter()
            .map(|o| document.objects[o.0 as usize].name.as_str())
            .collect();
        ui.label(
            RichText::new(if instances.is_empty() {
                "No instances yet.".to_owned()
            } else {
                format!("Instances: {}", instances.join(", "))
            })
            .weak(),
        );
        ui.label(
            RichText::new(
                "Edits here are made in every instance. Inputs (dashed) are connected by each \
                 instance to a place of another object.",
            )
            .weak(),
        );

        if !template.parameters.is_empty() {
            ui.label(RichText::new("Parameters").strong())
                .on_hover_text(
                    "Values each instance may set differently; mark them in the panels of nodes \
                 and arcs",
                );
            let mut rename: Option<(usize, String)> = None;
            let mut remove = None;
            for (i, parameter) in template.parameters.iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut text = parameter.name.clone();
                    if ui.text_edit_singleline(&mut text).changed() {
                        rename = Some((i, text));
                    }
                    if ui
                        .small_button("✕")
                        .on_hover_text("Not a parameter")
                        .clicked()
                    {
                        remove = Some(i);
                    }
                });
            }
            if let Some((i, text)) = rename {
                self.rename_parameter(index, i, text);
            }
            if let Some(i) = remove
                && let Some(document) = self.stash.as_mut()
            {
                document.templates[index].parameters.remove(i);
                templates::derive_all(document);
            }
        }

        ui.horizontal(|ui| {
            if ui
                .button("Place instance")
                .on_hover_text("A new instance in the middle of the net")
                .clicked()
            {
                let at = self.net_view_center().unwrap_or(egui::Pos2::ZERO);
                self.place_instance_at(index, at);
            }
            if ui
                .button("Delete template")
                .on_hover_text("Its instances stay, as plain objects")
                .clicked()
            {
                self.open_tab(None);
                templates::remove_template(&mut self.net, index);
                self.synced = self.net.clone();
            }
        });
        ui.separator();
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
            let values = &mut document.objects[o.0 as usize].values;
            if let Some(v) = values.remove(&old) {
                values.insert(name.clone(), v);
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
        if let Some(tab) = self.tab {
            self.place_in_template(tab, index, at);
            return;
        }
        if let Some(o) = templates::place_instance(&mut self.net, index, at) {
            self.synced = self.net.clone();
            self.select(Some(Selection::Object(o)));
            let name = self.net.objects[o.0 as usize].name.clone();
            self.info(format!(
                "{name} placed. Drag its name to move it. Connect its inputs (dashed) in its \
                 panel, or by a line from a dashed place to a place."
            ));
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
            self.error(format!(
                "{inner} cannot go into {outer}: a template would lie inside itself."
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
            self.info(format!(
                "{name} placed in {outer}: its instances now hold one too."
            ));
        }
    }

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
            Selection::Object(_) => None,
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
                Some(t) if objects.len() > 1 => format!("every {t} in it"),
                _ => object.name.clone(),
            }
        });
        match selection {
            Selection::Node(node @ Node::Transition(_)) => {
                let Some(r) = role(node) else { return };
                targets.push(("Delay", ParameterTarget::Delay { transition: r }));
                targets.push(("Priority", ParameterTarget::Priority { transition: r }));
                targets.push(("Channels", ParameterTarget::Channels { transition: r }));
            }
            Selection::Node(node @ Node::Place(p)) => {
                let Some(r) = role(node) else { return };
                if self.net.places[p.0 as usize].reference.is_none() {
                    targets.push(("Initial tokens", ParameterTarget::Tokens { place: r }));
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
                    "Weight",
                    ParameterTarget::Weight {
                        place,
                        transition,
                        direction: arc.direction,
                    },
                ));
            }
            Selection::Object(_) => return,
        }
        // Roles are given once the edit is in the template: wait a frame for new nodes.
        let Some(document) = self.stash.as_mut() else {
            return;
        };
        let template = &mut document.templates[index];
        ui.separator();
        ui.label(RichText::new("Per instance").strong())
            .on_hover_text(
                "A parameter: each instance may set its own value (in the instance's panel); the \
             value here is the default",
            );
        if let Some(reach) = &reach {
            ui.label(
                RichText::new(format!(
                    "A value of {} that sets this in {reach}",
                    template.name
                ))
                .weak(),
            );
        }
        let mut changed = false;
        for (label, target) in targets {
            let mut on = templates::parameter_for(template, target, &objects).is_some();
            if ui.checkbox(&mut on, label).changed() {
                templates::set_parameter(template, target, &objects, on);
                changed = true;
            }
        }
        if let Some(r) = input {
            let mut on = template.inputs.contains(&r);
            if ui
                .checkbox(&mut on, "Input")
                .on_hover_text(
                    "Each instance connects this place to a place of another object (it is \
                     drawn dashed there), or keeps it as a place of its own",
                )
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
            Selection::Node(Node::Place(p)) => ("Place", self.net.place_name(p).to_owned()),
            Selection::Node(n @ Node::Transition(_)) => {
                ("Transition", n.name(&self.net).to_owned())
            }
            Selection::Arc(i) => {
                let arc = &self.net.arcs[i];
                let place = self.net.place_name(arc.place).to_owned();
                let transition = Node::Transition(arc.transition).name(&self.net).to_owned();
                let text = match arc.direction {
                    Direction::Input => format!("{place} → {transition}"),
                    Direction::Output => format!("{transition} → {place}"),
                };
                ("Arc", text)
            }
            Selection::Object(_) => return,
        };
        ui.heading(heading);
        ui.label(RichText::new(name).strong());
        ui.label(
            RichText::new(format!(
                "In {object_name}, an instance of {}: it comes from the template.",
                template.name
            ))
            .weak(),
        );
        self.describe(ui, selection);

        // Where an input is connected.
        if let Selection::Node(Node::Place(p)) = selection {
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
                    | ParameterTarget::Channels { transition },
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
            ui.label(RichText::new(format!("Parameters of {object_name}")).strong());
            self.values_editor(ui, o, &template, &here);
        }
        ui.separator();
        self.template_buttons(ui, o, &template.name);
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
                    vec![format!("Initial tokens: {}", place.initial_tokens)]
                }
            }
            Selection::Node(Node::Transition(t)) => {
                let t = &net.transitions[t.0 as usize];
                vec![
                    format!("Priority: {}", t.priority),
                    crate::canvas::delay_text(&t.delay),
                    format!(
                        "Channels: {}",
                        t.channels.map_or("no limit".to_owned(), |c| c.to_string())
                    ),
                ]
            }
            Selection::Arc(i) => {
                let arc = &net.arcs[i];
                vec![
                    format!("Kind: {}", arc.kind),
                    format!("Weight: {}", arc.weight),
                ]
            }
            Selection::Object(_) => Vec::new(),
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
        let current = net.places[p.0 as usize].reference;
        let text = current.map_or("Not connected (own place)".to_owned(), |q| {
            net.qualified_place_name(q)
        });
        let mut chosen = current;
        ui.horizontal(|ui| {
            ui.label("Connected to").on_hover_text(
                "An input of the template: the place of another object it stands for. You can \
                 also draw a line from it to a place",
            );
            egui::ComboBox::from_id_salt("input-target")
                .selected_text(text)
                .show_ui(ui, |ui| {
                    ui.selectable_value(&mut chosen, None, "Not connected (own place)");
                    for (q, name) in &targets {
                        ui.selectable_value(&mut chosen, Some(*q), name);
                    }
                });
        });
        if chosen != current {
            self.net.places[p.0 as usize].reference = chosen;
            self.expected = true;
        }
    }

    /// Editors of parameters `which` of `template` for instance `o`.
    fn values_editor(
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
                    && ui
                        .small_button("↺")
                        .on_hover_text("Back to the template's value")
                        .clicked()
                {
                    reset = true;
                }
            });
            match &mut value {
                ParameterValue::Delay(d) => crate::simulate::delay_editor(ui, d),
                ParameterValue::Number(n) => {
                    ui.add(egui::DragValue::new(n).speed(0.1));
                }
                ParameterValue::Tokens(n) => {
                    ui.add(
                        egui::DragValue::new(n)
                            .speed(0.1)
                            .custom_parser(crate::numbers::parse_count),
                    );
                }
                ParameterValue::Channels(c) => crate::simulate::channels_editor(ui, c),
            }
            if matches!(parameter.target, ParameterTarget::Weight { .. })
                && let ParameterValue::Number(n) = &mut value
                && *n == 0
            {
                *n = 1;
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

    /// Open the template, or unlink the instance.
    fn template_buttons(&mut self, ui: &mut egui::Ui, o: ObjectId, name: &str) {
        let index = self.net.templates.iter().position(|t| t.name == name);
        ui.horizontal(|ui| {
            if ui
                .button("Edit template")
                .on_hover_text("Open the template: its edits are made in every instance")
                .clicked()
                && let Some(i) = index
            {
                self.open_tab(Some(i));
            }
            if ui
                .button("Unlink")
                .on_hover_text("Make this object a plain one, edited on its own")
                .clicked()
            {
                templates::unlink(&mut self.net, o);
                self.synced = self.net.clone();
            }
        });
    }

    /// The template part of an object's panel.
    pub(crate) fn template_section(&mut self, ui: &mut egui::Ui, o: ObjectId) {
        ui.separator();
        if templates::inside_instance(&self.net, o)
            && let Some(root) = templates::instance_root(&self.net, o)
        {
            let root_name = self.net.objects[root.0 as usize].name.clone();
            let template = self.net.objects[root.0 as usize]
                .template
                .clone()
                .unwrap_or_default();
            ui.label(
                RichText::new(format!(
                    "Part of {root_name}, an instance of {template}: it comes from that template. \
                     Open {template} to change it."
                ))
                .weak(),
            );
            return;
        }
        let Some(template) = templates::template_of(&self.net, o).cloned() else {
            if ui
                .button("Make template")
                .on_hover_text(
                    "A template made of this object, which becomes its first instance; more \
                     instances come from the Templates panel",
                )
                .clicked()
            {
                self.template_from_object(o);
            }
            return;
        };
        ui.label(format!("Instance of {}", template.name));
        let inputs = template.inputs.len();
        if inputs > 0 {
            ui.label(
                RichText::new(format!(
                    "{inputs} inputs: select a dashed place to connect it, or draw a line from \
                     it to a place."
                ))
                .weak(),
            );
        }
        if !template.parameters.is_empty() {
            ui.label(RichText::new("Parameters").strong());
            let all: Vec<usize> = (0..template.parameters.len()).collect();
            self.values_editor(ui, o, &template, &all);
        }
        self.template_buttons(ui, o, &template.name);
    }
}

/// A small button with a bookmark drawn on it: keeps a template in the library.
fn shelf_button(ui: &mut egui::Ui) -> egui::Response {
    let size = egui::vec2(22.0, 18.0);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        let painter = ui.painter();
        painter.rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        let stroke = egui::Stroke::new(1.5, visuals.fg_stroke.color);
        let c = rect.center();
        let p = |x: f32, y: f32| egui::pos2(c.x + x, c.y + y);
        // The ribbon, with a notch at the bottom.
        painter.add(egui::Shape::closed_line(
            vec![
                p(-4.5, -6.5),
                p(4.5, -6.5),
                p(4.5, 6.5),
                p(0.0, 3.0),
                p(-4.5, 6.5),
            ],
            stroke,
        ));
        // A small corner mark inside.
        painter.add(egui::Shape::line(
            vec![p(-2.0, -1.5), p(-2.0, -4.0), p(0.0, -4.0)],
            stroke,
        ));
    }
    response
}
