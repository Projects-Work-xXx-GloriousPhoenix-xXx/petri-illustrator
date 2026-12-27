//! The Templates panel: templates, the library and the objects of the net.

use super::{TemplateDrag, TemplateSource};
use crate::app::{App, Mode};
use crate::diagram::Selection;
use crate::i18n::{tr, trf};
use crate::{diagram, templates};
use eframe::egui;
use eframe::egui::RichText;
use petri_core::{Net, ObjectId};

impl App {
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
        let names: Vec<(String, u64)> = {
            let document = self.stash.as_ref().unwrap_or(&self.net);
            document
                .templates
                .iter()
                .map(|t| (t.name.clone(), templates::how_many(document, &t.name)))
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
        use crate::tools_ui::{
            list_row, paint_cross, paint_export, paint_plus, row_icons, section_heading,
        };
        section_heading(
            ui,
            tr("Library"),
            tr(
                "Templates kept on this computer for any net. The bookmark beside a template of the \
             net keeps it here. Drag one onto the net, or ＋, for an instance",
            ),
        );
        self.library_buttons(ui);
        if self.library.is_empty() {
            ui.label(RichText::new(tr("Empty")).weak());
            return;
        }
        let names: Vec<String> = self.library.iter().map(|t| t.name.clone()).collect();
        let (mut export, mut remove) = (None, None);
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
                (paint_export, tr("Write it to a file")),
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
                Some(1) => export = Some(k),
                Some(2) => remove = Some(k),
                _ => {
                    row.on_hover_text(tr("Drag onto the net for an instance there"));
                }
            }
        }
        if let Some(k) = export {
            self.ask_export_library(ui.ctx(), Some(&names[k]));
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
                // As on the canvas.
                if ui.input(|i| i.modifiers.command) {
                    self.toggle(Selection::Object(o));
                } else {
                    self.select(Some(Selection::Object(o)));
                }
            }
        }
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
}

/// Where an instance of `pattern` goes near `at` without lying on nodes of `net`: `at` if it is
/// free, else the nearest free spot on a grid of the instance's own size around it.
pub(super) fn free_spot(net: &Net, pattern: &Net, at: egui::Pos2) -> egui::Pos2 {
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
