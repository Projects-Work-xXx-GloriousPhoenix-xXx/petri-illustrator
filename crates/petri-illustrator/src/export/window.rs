//! The export window and its run.

use super::cards::draw_cards;
use super::files::{Settings, file_name, fused, layout, write};
use super::{Group, Picture};
use crate::i18n::{in_language, language, tr, trf};
use crate::languages_ui::language_box;
use eframe::egui;
use eframe::egui::{Rect, Vec2};
use petri_core::CrossingStyle;
use std::path::{Path, PathBuf};

/// How an export that runs apart from the window is going.
#[derive(Debug, Default)]
pub(crate) struct Progress {
    pub(crate) total: usize,
    pub(crate) done: usize,
    /// The file being written.
    pub(crate) current: String,
    /// When it is over: what to tell the user, or the error.
    pub(crate) outcome: Option<Result<String, String>>,
}

/// An export writing its files on a thread of its own: rasterizing at 4× takes a while.
#[derive(Debug)]
pub(crate) struct Job {
    pub(crate) progress: std::sync::Arc<std::sync::Mutex<Progress>>,
}

impl Job {
    pub(crate) fn start(
        ctx: &egui::Context,
        targets: Vec<(PathBuf, Picture)>,
        settings: Settings,
        done: String,
    ) -> Self {
        let progress = std::sync::Arc::new(std::sync::Mutex::new(Progress {
            total: targets.len(),
            ..Progress::default()
        }));
        let (shared, ctx) = (progress.clone(), ctx.clone());
        let set = move |f: &dyn Fn(&mut Progress)| {
            if let Ok(mut p) = shared.lock() {
                f(&mut p);
            }
            ctx.request_repaint();
        };
        std::thread::spawn(move || {
            let result = write(&targets, &settings, |k, path| {
                let name = path
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default();
                set(&|p| {
                    p.done = k;
                    p.current.clone_from(&name);
                });
            });
            set(&|p| {
                p.done = p.total;
                p.outcome = Some(result.clone().map(|()| done.clone()));
            });
        });
        Self { progress }
    }
}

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
                    .add_enabled(count > 0, egui::Button::new(tr("Export…")))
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

    /// The window of an export that is writing its files, and its outcome when it is over.
    fn export_progress(&mut self, ctx: &egui::Context) {
        let Some(job) = &self.export_job else {
            return;
        };
        let (total, done, current, outcome) = match job.progress.lock() {
            Ok(mut p) => (p.total, p.done, p.current.clone(), p.outcome.take()),
            Err(_) => (
                1,
                1,
                String::new(),
                Some(Err(tr("the export stopped").to_owned())),
            ),
        };
        if let Some(outcome) = outcome {
            self.export_job = None;
            match outcome {
                Ok(done) => {
                    self.info(done);
                    self.export.open = false;
                }
                Err(e) => self.error(trf!("Could not export: {e}", e = crate::i18n::problem(&e))),
            }
            return;
        }
        egui::Window::new(tr("Exporting"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| {
                ui.set_min_width(320.0);
                #[allow(clippy::cast_precision_loss)]
                let share = done as f32 / total.max(1) as f32;
                ui.add(
                    egui::ProgressBar::new(share)
                        .text(trf!("{done} of {total}", done, total))
                        .animate(true),
                );
                ui.label(egui::RichText::new(trf!("Writing {current}", current)).weak());
            });
    }

    /// Draws the pictures `settings` asks for of `document` (of templates, only the one named
    /// `only_template` if given), whatever tab is shown.
    pub(crate) fn draw_pictures(
        &mut self,
        ctx: &egui::Context,
        document: &petri_core::Net,
        settings: &Settings,
        only_template: Option<&str>,
    ) -> Vec<Picture> {
        let in_window = (self.crossings, self.link_crossings);
        let sizes = [self.crossing_size, self.link_crossing_size];
        let [arcs, links] = settings.mark_sizes;
        self.crossing_size = arcs.unwrap_or(sizes[0]);
        self.link_crossing_size = links.unwrap_or(sizes[1]);
        self.colour_names = settings.colour_names;
        self.crossings = settings.crossings.unwrap_or(in_window.0);
        self.link_crossings = settings.link_crossings.unwrap_or(in_window.1);
        let pictures = in_language(settings.language.unwrap_or_else(language), || {
            self.draw_in_language(ctx, document, settings, only_template)
        });
        (self.crossings, self.link_crossings) = in_window;
        [self.crossing_size, self.link_crossing_size] = sizes;
        self.colour_names = false;
        pictures
    }

    fn draw_in_language(
        &mut self,
        ctx: &egui::Context,
        document: &petri_core::Net,
        settings: &Settings,
        only_template: Option<&str>,
    ) -> Vec<Picture> {
        let has_objects = !document.objects.is_empty();
        // Draw from the whole net, whatever tab is shown; put back after.
        let saved = (
            std::mem::replace(&mut self.net, document.clone()),
            self.stash.take(),
            self.tab.take(),
        );
        // Each picture of the model is drawn in its own view, with its own layout.
        let unfolded = crate::views::in_view(document, petri_core::View::Objects);
        let mut pictures = Vec::new();
        if settings.net && document.has_view(petri_core::View::Net) {
            let net = crate::views::in_view(document, petri_core::View::Net);
            // With the copies of objects ×N, as the canvas shows them.
            let net = crate::net_copies::drawn(&net).map_or(net, |(net, _)| net);
            self.net = fused(&net);
            // Fused, the net has no references to hide: draw it as a plain net.
            self.net.view = petri_core::View::Objects;
            let picture = self.picture(ctx, "", None, settings.textbook, false);
            pictures.extend(picture.map(|p| p.in_group(Group::Net)));
        }
        if settings.model && document.has_view(petri_core::View::Objects) {
            self.net = unfolded.clone();
            let picture = self.picture(ctx, "model", None, settings.textbook, true);
            pictures.extend(picture.map(|p| p.in_group(Group::Model)));
        }
        if settings.folded && has_objects && document.has_view(petri_core::View::Folded) {
            self.net = crate::views::in_view(document, petri_core::View::Folded);
            let picture = self.picture(ctx, "folded", None, settings.textbook, true);
            pictures.extend(picture.map(|p| p.in_group(Group::Folded)));
        }
        if settings.objects && has_objects {
            self.net = unfolded.clone();
            for frame in crate::diagram::frames(&unfolded) {
                let crop = Rect::from_min_max(
                    frame.rect.min - Vec2::new(0.0, crate::diagram::FRAME_TITLE),
                    frame.rect.max,
                )
                .expand(2.0);
                let object = &unfolded.objects[frame.object.0 as usize];
                let name = object.name.clone();
                // A figure has a title instead of the frame.
                let header = match &object.template {
                    Some(t) => vec![object.label(), trf!("an instance of {t}", t)],
                    None => vec![object.label()],
                };
                let picture =
                    self.picture(ctx, name, Some(crop), settings.textbook, !settings.textbook);
                pictures.extend(picture.map(|p| {
                    let p = p.in_group(Group::Object);
                    if settings.textbook {
                        p.with_header(&header)
                    } else {
                        p
                    }
                }));
            }
        }
        if settings.templates {
            for (i, template) in document.templates.iter().enumerate() {
                if only_template.is_some_and(|name| name != template.name) {
                    continue;
                }
                self.net = template.net.clone();
                self.stash = Some(document.clone());
                self.tab = Some(i);
                let instances: Vec<String> = crate::templates::instances(document, &template.name)
                    .into_iter()
                    .map(|o| document.objects[o.0 as usize].label())
                    .collect();
                let mut header = vec![template.name.clone()];
                match crate::templates::how_many(document, &template.name) {
                    0 => {}
                    1 => header.push(trf!("1 instance: {a}", a = instances[0])),
                    n => header.push(trf!("{n} instances: {a}", n, a = instances.join(", "))),
                }
                let picture =
                    self.picture(ctx, template.name.clone(), None, settings.textbook, false);
                pictures.extend(picture.map(|p| p.in_group(Group::Template).with_header(&header)));
            }
            self.stash = None;
            self.tab = None;
        }
        if settings.scheme && has_objects {
            let mut texts = Vec::new();
            // The view of the net has no frames to place the cards by.
            let placed = match document.view {
                petri_core::View::Net => &unfolded,
                _ => document,
            };
            let picture = Picture::capture(ctx, "objects", None, |painter| {
                texts = draw_cards(painter, placed);
            });
            pictures.extend(picture.map(|p| {
                p.with_texts(texts, settings.textbook)
                    .in_group(Group::Scheme)
            }));
        }
        (self.net, self.stash, self.tab) = saved;
        pictures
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
