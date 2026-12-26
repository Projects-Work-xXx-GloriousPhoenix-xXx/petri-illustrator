//! The templates panel, the tabs above the canvas, and the panels of templates and instances.

use crate::i18n::{tr, trf};
use eframe::egui::{self, RichText};
use petri_core::{
    Direction, Net, ObjectId, ParameterTarget, ParameterValue, PlaceId, Template, TransitionId,
};

use crate::app::{App, Mode};
use crate::diagram::{self, Node, Selection};
use crate::templates;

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
        use crate::tools_ui::{
            list_row, paint_bookmark, paint_cross, paint_plus, quiet_button, row_icons,
            section_heading,
        };
        ui.spacing_mut().item_spacing.y = 2.0;
        section_heading(
            ui,
            tr("Templates"),
            tr(
                "A template is a pattern of a Petri object: its instances follow it, each with its \
             own name, priority and parameter values. Click one to open it in its tab; drag it \
             onto the net, or ＋, for an instance.",
            ),
        );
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
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            if quiet_button(ui, editing, tr("＋ New"))
                .on_hover_text(tr("An empty template, opened for editing"))
                .clicked()
            {
                self.new_template();
            }
            ui.label(RichText::new("·").weak());
            let source = self.template_source();
            let hint = match &source {
                Some(TemplateSource::Object(_)) => tr(
                    "A template made of the selected Petri object, which becomes its first \
                     instance. Places of other objects it uses become inputs",
                ),
                Some(TemplateSource::Selection) => tr(
                    "A template made of what is selected: it becomes a Petri object, the \
                     template's first instance. Places of other objects it uses become inputs",
                ),
                Some(TemplateSource::Loose) => tr(
                    "A template made of the nodes that are in no Petri object: they become one, \
                     the template's first instance",
                ),
                None => "",
            };
            if quiet_button(ui, editing && source.is_some(), tr("From object"))
                .on_hover_text(hint)
                .on_disabled_hover_text(tr(
                    "A template made of a Petri object, or of the selected nodes: select some \
                     that are not in a template instance, on the Net tab",
                ))
                .clicked()
                && let Some(source) = source
            {
                self.template_from(source);
            }
        });
        for (i, (name, count)) in names.iter().enumerate() {
            let open = self.tab == Some(i);
            // Drag the name onto the net for an instance there.
            let id = egui::Id::unique(("template-drag", i));
            let row = ui
                .dnd_drag_source(id, TemplateDrag::Net(i), |ui| {
                    list_row(ui, name, &format!("{count}"), open, 0)
                })
                .inner;
            let stored = self.library.iter().any(|t| t.name == *name);
            let keep = if stored {
                tr("Update it in the library, for other nets")
            } else {
                tr("Keep it in the library, for other nets")
            };
            let icons = [
                (
                    paint_plus as crate::tools_ui::PaintFn,
                    tr("Place an instance in the middle of the net"),
                ),
                (paint_bookmark, keep),
                (
                    paint_cross,
                    tr("Delete the template; its instances stay, as plain objects"),
                ),
            ];
            let mut delete = false;
            egui::Popup::context_menu(&row).show(|ui| {
                if ui
                    .add_enabled(editing, egui::Button::new(tr("Delete template")))
                    .clicked()
                {
                    delete = true;
                }
            });
            match row_icons(ui, row.rect, id.with("icons"), &icons) {
                Some(0) if editing => {
                    let at = if self.tab.is_none() {
                        self.canvas_center
                    } else {
                        self.net_view_center()
                    };
                    self.open_tab(None);
                    let pattern = self.net.templates[i].net.clone();
                    let at = free_spot(&self.net, &pattern, at.unwrap_or(egui::Pos2::ZERO));
                    self.place_instance_at(i, at);
                }
                Some(1) => self.save_to_library(i),
                Some(2) if editing => delete = true,
                _ => {
                    let row = row.on_hover_text(trf!("{count} instances. Click to open it in its tab and edit it; drag onto the net for an instance there", count));
                    if row.clicked() && editing {
                        self.open_tab(if open { None } else { Some(i) });
                    }
                }
            }
            if delete {
                self.delete_template(i);
                // The rows after it have moved up; draw them next frame.
                break;
            }
        }
        if names.is_empty() {
            ui.label(RichText::new(tr("None yet")).weak());
        }
        ui.add_space(8.0);
        self.library_section(ui, editing);
        ui.add_space(8.0);
        self.objects_section(ui);
    }

    /// The library: templates kept between sessions, for any net.
    fn library_section(&mut self, ui: &mut egui::Ui, editing: bool) {
        use crate::tools_ui::{list_row, paint_cross, paint_plus, row_icons, section_heading};
        section_heading(
            ui,
            tr("Library"),
            tr(
                "Templates kept on this computer for any net. The bookmark beside a template of the \
             net keeps it here. Drag one onto the net, or ＋, for an instance",
            ),
        );
        if self.library.is_empty() {
            ui.label(RichText::new(tr("Empty")).weak());
            return;
        }
        let names: Vec<String> = self.library.iter().map(|t| t.name.clone()).collect();
        let mut remove = None;
        for (k, name) in names.iter().enumerate() {
            let id = egui::Id::unique(("library-drag", k));
            let row = ui
                .dnd_drag_source(id, TemplateDrag::Library(k), |ui| {
                    list_row(ui, name, "", false, 0)
                })
                .inner;
            let icons = [
                (
                    paint_plus as crate::tools_ui::PaintFn,
                    tr("Place an instance in the middle of the net"),
                ),
                (
                    paint_cross,
                    tr("Remove it from the library (nets using it keep their copy)"),
                ),
            ];
            match row_icons(ui, row.rect, id.with("icons"), &icons) {
                Some(0) if editing => {
                    let at = if self.tab.is_none() {
                        self.canvas_center
                    } else {
                        self.net_view_center()
                    };
                    self.open_tab(None);
                    let pattern = self.library[k].net.clone();
                    let at = free_spot(&self.net, &pattern, at.unwrap_or(egui::Pos2::ZERO));
                    self.place_dragged(TemplateDrag::Library(k), at);
                }
                Some(1) => remove = Some(k),
                _ => {
                    row.on_hover_text(tr("Drag onto the net for an instance there"));
                }
            }
        }
        if let Some(k) = remove {
            let name = self.library.remove(k).name;
            self.info(trf!("{name} removed from the library.", name));
        }
    }

    /// The Petri objects of the net shown, as a tree of what lies in what; a click selects one.
    fn objects_section(&mut self, ui: &mut egui::Ui) {
        use crate::tools_ui::{list_row, section_heading};
        section_heading(
            ui,
            tr("Objects"),
            tr(
                "The Petri objects, each under the object it lies in. Click one to select it on the \
             net",
            ),
        );
        let mut rows: Vec<(ObjectId, usize)> = Vec::new();
        let mut todo: Vec<(ObjectId, usize)> = self
            .net
            .children(None)
            .into_iter()
            .rev()
            .map(|o| (o, 0))
            .collect();
        while let Some((o, depth)) = todo.pop() {
            rows.push((o, depth));
            todo.extend(
                self.net
                    .children(Some(o))
                    .into_iter()
                    .rev()
                    .map(|c| (c, depth + 1)),
            );
        }
        if rows.is_empty() {
            ui.label(RichText::new(tr("None yet")).weak());
            return;
        }
        for (o, depth) in rows {
            let object = &self.net.objects[o.0 as usize];
            let name = object.label();
            let template = object.template.clone().unwrap_or_default();
            let selected = self.selection.contains(&Selection::Object(o));
            let row = list_row(ui, &name, &template, selected, depth);
            if row.clicked() {
                self.select(Some(Selection::Object(o)));
            }
        }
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
            replaced = match self.library.iter_mut().find(|s| s.name == t.name) {
                Some(stored) => {
                    *stored = t.clone();
                    true
                }
                None => {
                    self.library.push(t.clone());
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

    pub(crate) fn tabs(&mut self, ui: &mut egui::Ui) {
        let names: Vec<String> = self
            .all_templates()
            .iter()
            .map(|t| t.name.clone())
            .collect();
        ui.horizontal(|ui| {
            if ui.selectable_label(self.tab.is_none(), tr("Net")).clicked() {
                self.open_tab(None);
            }
            let editing = self.mode == Mode::Edit;
            for (i, name) in names.iter().enumerate() {
                let open = self.tab == Some(i);
                let response = ui.selectable_label(open, trf!("Template: {name}", name));
                if response.clicked() && editing {
                    self.open_tab(Some(i));
                }
                let mut delete = false;
                egui::Popup::context_menu(&response).show(|ui| {
                    if open && ui.button(tr("Close tab")).clicked() {
                        self.open_tab(None);
                    }
                    if ui
                        .add_enabled(editing, egui::Button::new(tr("Delete template")))
                        .clicked()
                    {
                        delete = true;
                    }
                });
                if delete {
                    self.delete_template(i);
                    break;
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
        ui.heading(tr("Template"));
        // While it is edited it may be unfinished; it says what is left.
        let all = diagram::all_nodes(&self.net);
        if let Some(problem) = self.unfinished_text(&all) {
            ui.label(
                RichText::new(trf!(
                    "Not finished, so it cannot be placed or kept yet: {problem}.",
                    problem = crate::i18n::problem(&problem)
                ))
                .color(ui.visuals().warn_fg_color),
            );
        }
        let mut name = template.name.clone();
        ui.horizontal(|ui| {
            ui.label(tr("Name"));
            crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut name));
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
                tr("No instances yet.").to_owned()
            } else {
                trf!("Instances: {a}", a = instances.join(", "))
            })
            .weak(),
        );
        ui.label(
            RichText::new(tr(
                "Edits here are made in every instance. Inputs (dashed) are connected by each \
                 instance to a place of another object.",
            ))
            .weak(),
        );

        if !template.parameters.is_empty() {
            ui.label(RichText::new(tr("Parameters")).strong())
                .on_hover_text(tr(
                    "Values each instance may set differently; mark them in the panels of nodes \
                 and arcs",
                ));
            let mut rename: Option<(usize, String)> = None;
            let mut remove = None;
            for (i, parameter) in template.parameters.iter().enumerate() {
                ui.horizontal(|ui| {
                    let mut text = parameter.name.clone();
                    if crate::tools_ui::field(ui, |ui| ui.text_edit_singleline(&mut text)).changed()
                    {
                        rename = Some((i, text));
                    }
                    if crate::tools_ui::quiet_icon(ui, crate::tools_ui::paint_cross, tr("Remove"))
                        .on_hover_text(tr("Not a parameter"))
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
                .button(tr("Place instance"))
                .on_hover_text(tr("A new instance in the middle of the net"))
                .clicked()
            {
                let at = self.net_view_center().unwrap_or(egui::Pos2::ZERO);
                self.place_instance_at(index, at);
            }
            if ui
                .button(tr("Delete template"))
                .on_hover_text(tr("Its instances stay, as plain objects"))
                .clicked()
            {
                self.delete_template(index);
            }
        });
        ui.separator();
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
        let kept = templates::instances(&self.net, &name).len();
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
                if let Node::Place(p) = n {
                    self.instance_shared(ui, o, p);
                }
                self.instance_label(ui, o, n);
                // In the views of the objects it is where its template has it.
                if self.net.view == petri_core::View::Net {
                    self.node_position(ui, n);
                }
                self.node_arc_colors(ui, n);
                if let Node::Place(p) = n {
                    self.node_link_colors(ui, p);
                }
            }
            Selection::Object(_) | Selection::Link(_) => {}
        }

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
        let current = net.places[p.0 as usize].reference;
        let text = current.map_or(tr("Not connected (own place)").to_owned(), |q| {
            net.qualified_place_name(q)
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
                        for (q, name) in &targets {
                            ui.selectable_value(&mut chosen, Some(*q), name);
                        }
                    });
            });
        });
        if chosen != current {
            let place = &mut self.net.places[p.0 as usize];
            place.reference = chosen;
            place.line = place.line.redrawn(None);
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
            match &mut value {
                ParameterValue::Delay(d) => crate::simulate::delay_editor(ui, d),
                ParameterValue::Number(n) => {
                    crate::tools_ui::number(ui, egui::DragValue::new(n).speed(0.1));
                }
                ParameterValue::Tokens(n) => {
                    crate::tools_ui::number(
                        ui,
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

    /// Open the template, or unlink the instance.
    fn template_buttons(&mut self, ui: &mut egui::Ui, o: ObjectId, name: &str) {
        let index = self.net.templates.iter().position(|t| t.name == name);
        ui.horizontal(|ui| {
            if ui
                .button(tr("Edit template"))
                .on_hover_text(tr(
                    "Open the template: its edits are made in every instance",
                ))
                .clicked()
                && let Some(i) = index
            {
                self.open_tab(Some(i));
            }
            if ui
                .button(tr("Unlink"))
                .on_hover_text(tr("Make this object a plain one, edited on its own"))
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
                RichText::new(trf!("Part of {root_name}, an instance of {template}: it comes from that template. Open {template} to change it.", root_name, template))
                .weak(),
            );
            return;
        }
        let Some(template) = templates::template_of(&self.net, o).cloned() else {
            if ui
                .button(tr("Make template"))
                .on_hover_text(tr(
                    "A template made of this object, which becomes its first instance; more \
                     instances come from the Templates panel",
                ))
                .clicked()
            {
                self.template_from_object(o);
            }
            return;
        };
        ui.label(trf!("Instance of {name}", name = template.name));
        let inputs = template.inputs.len();
        if inputs > 0 {
            ui.label(
                RichText::new(trf!("{inputs} inputs: select a dashed place to connect it, or draw a line from it to a place.", inputs))
                .weak(),
            );
        }
        if !template.parameters.is_empty() {
            ui.label(RichText::new(tr("Parameters")).strong());
            let all: Vec<usize> = (0..template.parameters.len()).collect();
            self.values_editor(ui, o, &template, &all);
        }
        let turn = self.net.objects[o.0 as usize].rotation;
        let mut degrees = turn;
        ui.horizontal(|ui| {
            ui.label(tr("Rotation"));
            crate::tools_ui::number(
                ui,
                egui::DragValue::new(&mut degrees)
                    .speed(1.0)
                    .range(0.0..=359.0)
                    .suffix("°"),
            )
            .on_hover_text(tr(
                "Turns the template's layout in this instance, clockwise",
            ));
            if ui.button("−90°").clicked() {
                degrees -= 90.0;
            }
            if ui.button("+90°").clicked() {
                degrees += 90.0;
            }
        });
        if degrees != turn {
            templates::rotate(&mut self.net, o, degrees);
            self.expected = true;
        }
        self.template_buttons(ui, o, &template.name);
    }
}

/// Where an instance of `pattern` goes near `at` without lying on nodes of `net`: `at` if it is
/// free, else the nearest free spot on a grid of the instance's own size around it.
fn free_spot(net: &Net, pattern: &Net, at: egui::Pos2) -> egui::Pos2 {
    // Room for the nodes' labels and the object's frame with its title, on each side.
    let margin = crate::geometry::PLACE_RADIUS + 70.0;
    let mut size = egui::Rect::NOTHING;
    for node in diagram::nodes(pattern) {
        size.extend_with(node.position(pattern));
    }
    let size = if size.width() >= 0.0 {
        size.size() + egui::Vec2::splat(2.0 * margin)
    } else {
        egui::Vec2::splat(2.0 * margin)
    };
    let taken: Vec<egui::Pos2> = diagram::nodes(net).map(|n| n.position(net)).collect();
    let free = |c: egui::Pos2| {
        let rect = egui::Rect::from_center_size(c, size);
        !taken.iter().any(|&p| rect.contains(p))
    };
    // Rings of spots around `at`, nearest first.
    for ring in 0..12_i32 {
        let mut spots: Vec<egui::Pos2> = Vec::new();
        for i in -ring..=ring {
            for j in -ring..=ring {
                if i.abs().max(j.abs()) == ring {
                    #[expect(clippy::cast_precision_loss, reason = "small numbers")]
                    spots.push(at + egui::Vec2::new(i as f32 * size.x, j as f32 * size.y));
                }
            }
        }
        spots.sort_by(|a, b| a.distance(at).total_cmp(&b.distance(at)));
        if let Some(&spot) = spots.iter().find(|&&s| free(s)) {
            return spot;
        }
    }
    at
}

#[cfg(test)]
mod free_spot_tests {
    use super::*;

    #[test]
    fn a_new_instance_goes_beside_what_is_already_there() {
        let mut pattern = Net::new("Queue");
        diagram::add_place(&mut pattern, egui::Pos2::new(0.0, 0.0));
        diagram::add_place(&mut pattern, egui::Pos2::new(200.0, 0.0));
        let mut net = Net::new("net");
        let at = egui::Pos2::new(500.0, 500.0);
        // An empty net: right there.
        assert_eq!(free_spot(&net, &pattern, at), at);
        diagram::add_place(&mut net, egui::Pos2::new(450.0, 500.0));
        diagram::add_place(&mut net, egui::Pos2::new(550.0, 500.0));
        let spot = free_spot(&net, &pattern, at);
        assert_ne!(spot, at);
        let rect = egui::Rect::from_center_size(spot, egui::Vec2::new(380.0, 180.0));
        assert!(!rect.contains(egui::Pos2::new(450.0, 500.0)));
        assert!(!rect.contains(egui::Pos2::new(550.0, 500.0)));
    }
}
