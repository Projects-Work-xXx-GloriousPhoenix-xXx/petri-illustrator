//! The export window and its run.

mod drawing;
mod job;

pub(crate) use job::Job;

use super::Group;
use super::files::{file_name, layout};
use crate::i18n::{language, tr, trf};
use crate::languages_ui::language_box;
use eframe::egui;
use petri_core::CrossingStyle;
use std::path::Path;

pub(super) fn display(path: &Path) -> String {
    path.display().to_string()
}

/// The choice of one view of the net to export; not to be ticked while the net has no such view.
fn view_choice(ui: &mut egui::Ui, made: bool, chosen: &mut bool, text: &str) -> egui::Response {
    if made {
        return ui.checkbox(chosen, text);
    }
    ui.add_enabled(false, egui::Checkbox::new(&mut false, text))
        .on_disabled_hover_text(tr(
            "The document has no such view: add it with ＋ at the top of the window",
        ))
}

impl crate::app::App {
    /// The export window: what to export, in what format.
    pub(crate) fn export_window(&mut self, ctx: &egui::Context) {
        if self.export_job.is_some() {
            self.export_progress(ctx);
            return;
        }
        if !self.export.open {
            return;
        }
        let document = self.document();
        let objects = document.objects.len();
        let templates = document.templates.len();
        // Only the views the user has made have a drawing to export.
        let has = |view| document.has_view(view);
        let net = has(petri_core::View::Net);
        let model = has(petri_core::View::Objects);
        let folded = objects > 0 && has(petri_core::View::Folded);
        let mut open = true;
        let mut go = false;
        let in_window = [
            (self.crossings, self.crossing_size),
            (self.link_crossings, self.link_crossing_size),
        ];
        let coloured = document.knows_colours();
        let bound =
            document.has_bindings() || document.templates.iter().any(|t| t.net.has_bindings());
        let by_name = self.parameter_names;
        let settings = &mut self.export;
        egui::Window::new(tr("Export picture"))
            .open(&mut open)
            .collapsible(false)
            .resizable(false)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(tr("Style"));
                    ui.selectable_value(&mut settings.textbook, true, tr("Figure"))
                        .on_hover_text(tr(
                            "As figures in a report: black on white, places shared with other \
                             objects shaded, parameters in italics, DejaVu Sans",
                        ));
                    ui.selectable_value(&mut settings.textbook, false, tr("As on the canvas"))
                        .on_hover_text(tr("As the editor draws it, in the light theme"));
                });
                ui.separator();
                ui.label(egui::RichText::new(tr("What")).strong());
                view_choice(ui, net, &mut settings.net, tr("The Petri net")).on_hover_text(tr(
                    "The one net the model stands for: every reference place fused into its \
                     place, without objects",
                ));
                view_choice(ui, model, &mut settings.model, tr("The Petri-object model"))
                    .on_hover_text(tr(
                        "The objects in their frames, with dashed lines from each reference place \
                     to its place",
                    ));
                view_choice(
                    ui,
                    folded,
                    &mut settings.folded,
                    tr("The Petri-object model, folded"),
                )
                .on_hover_text(tr("The objects as boxes, laid out as in the Folded view"));
                ui.add_enabled(
                    objects > 0,
                    egui::Checkbox::new(
                        &mut settings.objects,
                        trf!("Each Petri object, a picture each ({objects})", objects),
                    ),
                );
                ui.add_enabled(
                    templates > 0,
                    egui::Checkbox::new(
                        &mut settings.templates,
                        trf!("Each template ({templates})", templates),
                    ),
                );
                ui.add_enabled(
                    objects > 0,
                    egui::Checkbox::new(&mut settings.scheme, tr("Scheme of the objects")),
                )
                .on_hover_text(tr(
                    "A card per object with the places it shares (its ports), and lines \
                     between the ports of one place",
                ));
                ui.separator();
                ui.horizontal(|ui| {
                    ui.label(tr("Format"));
                    ui.selectable_value(&mut settings.png, false, "SVG")
                        .on_hover_text(tr(
                            "Vector: sharp at any size, editable in Inkscape and others",
                        ));
                    ui.selectable_value(&mut settings.png, true, "PNG");
                });
                if settings.png {
                    ui.horizontal(|ui| {
                        ui.label(tr("Scale"));
                        for scale in [1.0, 2.0, 3.0, 4.0] {
                            ui.selectable_value(&mut settings.scale, scale, format!("{scale}×"));
                        }
                    });
                }
                ui.horizontal(|ui| {
                    ui.label(tr("Background"));
                    ui.selectable_value(&mut settings.transparent, false, tr("White"));
                    ui.selectable_value(&mut settings.transparent, true, tr("Transparent"));
                });
                if coloured {
                    ui.checkbox(&mut settings.colour_names, tr("Names of token colours"))
                        .on_hover_text(tr(
                            "Beside the dots of arcs and under the names of places: for a black \
                             and white print",
                        ));
                }
                if bound {
                    let mut by_name = settings.parameter_names.unwrap_or(by_name);
                    if (ui.checkbox(&mut by_name, tr("Show names of model parameters"))).changed() {
                        settings.parameter_names = Some(by_name);
                    }
                }
                egui::Grid::new("export-crossings").show(ui, |ui| {
                    ui.spacing_mut().slider_width = 60.0;
                    let mut sizes = settings.mark_sizes.iter_mut();
                    let chosen = [&mut settings.crossings, &mut settings.link_crossings];
                    let names = [tr("Crossings of arcs"), tr("Crossings of links")];
                    for ((chosen, name), in_window) in chosen.into_iter().zip(names).zip(in_window)
                    {
                        ui.label(name);
                        let shown = chosen.unwrap_or(in_window.0);
                        for style in CrossingStyle::ALL {
                            let name = crate::links::crossing_name(style);
                            if (ui.selectable_label(shown == style, name))
                                .on_hover_text(crate::links::crossing_hint(style))
                                .clicked()
                            {
                                *chosen = Some(style);
                            }
                        }
                        if let Some(size) = sizes.next() {
                            let mut wanted = size.unwrap_or(in_window.1);
                            if crate::crossings_ui::size_slider(ui, &mut wanted) {
                                *size = Some(wanted);
                            }
                        }
                        ui.end_row();
                    }
                });
                ui.horizontal(|ui| {
                    ui.checkbox(&mut settings.all_crossings, tr("Single crossings too"))
                        .on_hover_text(tr(
                            "Crossings that were given a style or a size of their own are drawn \
                             as chosen here too; the net keeps theirs",
                        ));
                    let chosen = settings.chooses_crossings();
                    if (ui.add_enabled(chosen, egui::Button::new(tr("As in the window"))))
                        .on_hover_text(tr("Crossings as chosen in the menu View"))
                        .clicked()
                    {
                        settings.crossings_as_in_window();
                    }
                });
                ui.horizontal(|ui| {
                    ui.label(tr("Language of captions")).on_hover_text(tr(
                        "Of the words added to the pictures, such as “an instance of”; the names \
                         in the net stay as they are",
                    ));
                    let shown = settings.language.unwrap_or_else(language);
                    if let Some(chosen) = language_box(ui, "caption_language", shown) {
                        settings.language = Some(chosen);
                    }
                });
                ui.separator();
                let count = usize::from(settings.net && net)
                    + usize::from(settings.model && model)
                    + usize::from(settings.folded && folded)
                    + if settings.objects && objects > 0 {
                        objects
                    } else {
                        0
                    }
                    + if settings.templates && templates > 0 {
                        templates
                    } else {
                        0
                    }
                    + usize::from(settings.scheme && objects > 0);
                ui.label(
                    egui::RichText::new(match count {
                        0 => tr("Choose what to export.").to_owned(),
                        1 => tr("One file: you choose its name.").to_owned(),
                        n => trf!("{n} files: you choose the folder.", n),
                    })
                    .weak(),
                );
                if ui
                    .add_enabled(count > 0, egui::Button::new(tr("Export")))
                    .clicked()
                {
                    go = true;
                }
            });
        if !open {
            self.export.open = false;
        }
        if go {
            self.run_export(ctx, &document);
        }
    }

    /// Draws the chosen pictures of `document` and writes them where the user says.
    fn run_export(&mut self, ctx: &egui::Context, document: &petri_core::Net) {
        let settings = self.export.clone();
        let mut pictures = self.draw_pictures(ctx, document, &settings, None);

        if pictures.is_empty() {
            self.info(tr("Nothing to export: the net is empty."));
            return;
        }
        let extension = settings.extension();
        let filter = if settings.png { "PNG" } else { "SVG" };
        let base = document.name.trim().to_owned();
        let (targets, done) = if pictures.len() == 1 {
            let only = pictures.remove(0);
            let name = match only.group {
                Group::Net => file_name(&[&base], extension),
                Group::Model => file_name(&[&base, "model"], extension),
                Group::Folded => file_name(&[&base, "model", "folded"], extension),
                Group::Scheme => file_name(&[&base, "links"], extension),
                Group::Object => file_name(&[&base, &only.name], extension),
                Group::Template => file_name(&[&base, "template", &only.name], extension),
            };
            let Some(path) = rfd::FileDialog::new()
                .add_filter(filter, &[extension])
                .set_file_name(name)
                .save_file()
            else {
                return;
            };
            let done = trf!("Exported {a}.", a = display(&path));
            (vec![(path, only)], done)
        } else {
            let Some(folder) = rfd::FileDialog::new()
                .set_title(tr("Folder for the pictures"))
                .pick_folder()
            else {
                return;
            };
            // A folder named after the net, with the net and the scheme, objects/ and templates/.
            let root = folder.join(file_name(&[&base], "").trim_end_matches('.'));
            let n = pictures.len();
            let done = trf!("Exported {n} pictures to {a}.", n, a = display(&root));
            (layout(&root, pictures, extension), done)
        };
        self.export_job = Some(Job::start(ctx, targets, settings, done));
    }
}
