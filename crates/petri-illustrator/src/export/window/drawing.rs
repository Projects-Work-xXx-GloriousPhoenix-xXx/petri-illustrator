//! The pictures of an export, drawn from the net.

use crate::export::cards::draw_cards;
use crate::export::files::{Settings, fused};
use crate::export::{Group, Picture};
use crate::i18n::{in_language, language, trf};
use eframe::egui;
use eframe::egui::{Rect, Vec2};
use petri_core::Net;

/// `document` without the styles and sizes of single crossings: all are drawn as the usual ones.
fn with_usual_crossings(document: &Net) -> Net {
    let mut document = document.clone();
    document.crossings.clear();
    for template in &mut document.templates {
        template.net.crossings.clear();
    }
    document
}

impl crate::app::App {
    /// Draws the pictures `settings` asks for of `document` (of templates, only the one named
    /// `only_template` if given), whatever tab is shown.
    pub(crate) fn draw_pictures(
        &mut self,
        ctx: &egui::Context,
        document: &petri_core::Net,
        settings: &Settings,
        only_template: Option<&str>,
    ) -> Vec<Picture> {
        let usual = (settings.all_crossings).then(|| with_usual_crossings(document));
        let document = usual.as_ref().unwrap_or(document);
        let in_window = (self.crossings, self.link_crossings);
        let sizes = [self.crossing_size, self.link_crossing_size];
        let [arcs, links] = settings.mark_sizes;
        self.crossing_size = arcs.unwrap_or(sizes[0]);
        self.link_crossing_size = links.unwrap_or(sizes[1]);
        self.colour_names = settings.colour_names;
        let by_name = self.parameter_names;
        self.parameter_names = settings.parameter_names.unwrap_or(by_name);
        self.crossings = settings.crossings.unwrap_or(in_window.0);
        self.link_crossings = settings.link_crossings.unwrap_or(in_window.1);
        let pictures = in_language(settings.language.unwrap_or_else(language), || {
            self.draw_in_language(ctx, document, settings, only_template)
        });
        (self.crossings, self.link_crossings) = in_window;
        [self.crossing_size, self.link_crossing_size] = sizes;
        self.colour_names = false;
        self.parameter_names = by_name;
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
            self.copies_from.take(),
        );
        // Each picture of the model is drawn in its own view, with its own layout.
        let unfolded = crate::views::in_view(document, petri_core::View::Objects);
        let mut pictures = Vec::new();
        if settings.net && document.has_view(petri_core::View::Net) {
            let net = crate::views::in_view(document, petri_core::View::Net);
            // With the copies of objects ×N, as the canvas shows them.
            let net = match crate::net_copies::drawn(&net, true) {
                Some((drawn, from)) => {
                    self.copies_from = Some(from);
                    drawn
                }
                None => net,
            };
            self.net = fused(&net);
            // Fused, the net has no references to hide: draw it as a plain net.
            self.net.view = petri_core::View::Objects;
            let picture = self.picture(ctx, "", None, settings.textbook, false);
            self.copies_from = None;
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
        (self.net, self.stash, self.tab, self.copies_from) = saved;
        pictures
    }
}
