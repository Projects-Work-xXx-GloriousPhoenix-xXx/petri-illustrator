//! The panel of a template that is open.

use crate::app::App;
use crate::i18n::{tr, trf};
use crate::{diagram, templates};
use eframe::egui;
use eframe::egui::RichText;
use petri_core::ObjectId;

impl App {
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
        let instances: Vec<String> = templates::instances(document, &template.name)
            .into_iter()
            .map(|o| document.objects[o.0 as usize].label())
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

    /// Open the template, or unlink the instance.
    pub(super) fn template_buttons(&mut self, ui: &mut egui::Ui, o: ObjectId, name: &str) {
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
            if self.can_draw()
                && ui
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
                0.0,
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
