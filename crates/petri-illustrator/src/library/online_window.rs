//! The window with the templates offered online.

use eframe::egui::{self, Color32, Key, Pos2, Rect, RichText, Sense, Vec2};

use super::online::{Offer, Online};
use super::{SITE, picture};
use crate::app::App;
use crate::i18n::{problem, tr, trf};

const WIDTH: f32 = 640.0;
const HEIGHT: f32 = 420.0;
const CARD: f32 = 132.0;
const PICTURE: Vec2 = Vec2::new(200.0, CARD);
const PADDING: f32 = 12.0;

impl App {
    pub(crate) fn open_online(&mut self, ctx: &egui::Context) {
        self.library_windows.online = Some(Online::read(ctx));
    }

    pub(super) fn online_window(&mut self, ctx: &egui::Context) {
        let Some(mut online) = self.library_windows.online.take() else {
            return;
        };
        online.receive();
        let (mut add, mut again, mut close) = (None, false, false);
        let frame = egui::Frame::popup(&ctx.global_style())
            .inner_margin(20)
            .corner_radius(12);
        let modal = egui::Modal::new(egui::Id::unique("templates-online"))
            .frame(frame)
            .show(ctx, |ui| {
                ui.set_width(WIDTH);
                heading(ui, &mut online);
                ui.add_space(12.0);
                match &mut online.answer {
                    None => middle(ui, |ui| {
                        ui.spinner();
                        ui.add_space(8.0);
                        ui.label(RichText::new(tr("Loading…")).weak());
                    }),
                    Some(Err(e)) => middle(ui, |ui| {
                        ui.label(tr("The templates could not be read."));
                        ui.label(RichText::new(problem(e)).weak());
                        ui.add_space(8.0);
                        again = ui.button(tr("Try again")).clicked();
                    }),
                    Some(Ok(offers)) => add = self.offers(ui, offers, &online.search),
                }
                ui.add_space(12.0);
                let row = Vec2::new(WIDTH, crate::new_ui::BUTTON);
                let layout = egui::Layout::right_to_left(egui::Align::Center);
                ui.allocate_ui_with_layout(row, layout, |ui| {
                    let button =
                        egui::Button::new(tr("Close")).min_size(crate::new_ui::BUTTON_SIZE);
                    close = ui.add(button).clicked();
                    let rest = egui::Layout::left_to_right(egui::Align::Center);
                    ui.with_layout(rest, |ui| {
                        let site = format!("{SITE}#/templates");
                        if ui
                            .link(tr("On the site"))
                            .on_hover_text(site.as_str())
                            .clicked()
                        {
                            ui.ctx().open_url(egui::OpenUrl::new_tab(site));
                        }
                    });
                });
            });
        if let Some(Ok(offers)) = &online.answer
            && let Some(Ok(templates)) = add.map(|i: usize| &offers[i].templates)
        {
            let templates = templates.clone();
            self.take_into_library(templates);
        }
        if again {
            let search = std::mem::take(&mut online.search);
            online = Online::read(ctx);
            online.search = search;
        }
        if !close && !modal.should_close() {
            self.library_windows.online = Some(online);
        }
    }

    /// The offers that `search` finds; which is to be added.
    fn offers(&mut self, ui: &mut egui::Ui, offers: &mut [Offer], search: &str) -> Option<usize> {
        let search = search.trim().to_lowercase();
        let found: Vec<usize> = (0..offers.len())
            .filter(|&i| {
                let o = &offers[i];
                o.name.to_lowercase().contains(&search)
                    || o.description.to_lowercase().contains(&search)
            })
            .collect();
        if found.is_empty() {
            let text = if offers.is_empty() {
                tr("No templates there yet")
            } else {
                tr("Nothing found")
            };
            middle(ui, |ui| {
                ui.label(RichText::new(text).weak());
            });
            return None;
        }
        let mut add = None;
        // A picture takes a while to draw: one a frame.
        let mut drawn = false;
        egui::ScrollArea::vertical()
            .auto_shrink(false)
            .min_scrolled_height(HEIGHT)
            .max_height(HEIGHT)
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 10.0;
                for i in found {
                    let size = Vec2::new(ui.available_width() - PADDING, CARD);
                    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
                    if !ui.is_rect_visible(rect) {
                        continue;
                    }
                    let dark = ui.visuals().dark_mode;
                    if !drawn && offers[i].picture.as_ref().is_none_or(|p| p.0 != dark) {
                        let picture = self.offer_picture(ui.ctx(), &offers[i], dark);
                        offers[i].picture = Some((dark, picture));
                        drawn = true;
                        ui.ctx().request_repaint();
                    }
                    if self.card(ui, rect, &offers[i]) {
                        add = Some(i);
                    }
                    // What was put on the card moved it up.
                    ui.advance_cursor_after_rect(rect);
                }
            });
        add
    }

    /// The offer's picture in the colours of the window.
    fn offer_picture(
        &mut self,
        ctx: &egui::Context,
        offer: &Offer,
        dark: bool,
    ) -> Option<egui::TextureHandle> {
        let templates = offer.templates.as_ref().ok()?;
        let drawing = self.template_picture(ctx, templates, &offer.name, false)?;
        let room = PICTURE - Vec2::splat(12.0);
        let scale = (room / drawing.size).min_elem().min(1.2) * ctx.pixels_per_point();
        let mut image = drawing.image(None, scale).ok()?;
        if dark {
            image = picture::for_dark(&image);
        }
        let name = format!("offer-{}", offer.name);
        Some(ctx.load_texture(name, image, egui::TextureOptions::LINEAR))
    }

    /// One offer: its picture, name and description. Whether it is to be added.
    fn card(&self, ui: &mut egui::Ui, rect: Rect, offer: &Offer) -> bool {
        let line = ui.visuals().widgets.noninteractive.bg_stroke;
        let painter = ui.painter();
        painter.rect(
            rect,
            8.0,
            Color32::TRANSPARENT,
            line,
            egui::StrokeKind::Inside,
        );
        let side = Rect::from_min_size(rect.min, PICTURE);
        painter.vline(side.right(), side.y_range(), line);
        if let Some((_, Some(texture))) = &offer.picture {
            let size = texture.resolution_vec2() / ui.ctx().pixels_per_point();
            let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
            let place = Rect::from_center_size(side.center(), size);
            painter.image(texture.id(), place, whole, Color32::WHITE);
        }
        let text = Rect::from_min_max(Pos2::new(side.right(), rect.top()), rect.max);
        let text = text.shrink(PADDING);
        let row = Rect::from_min_max(
            Pos2::new(text.left(), text.bottom() - ui.spacing().interact_size.y),
            text.max,
        );
        let about = Rect::from_min_max(text.min, Pos2::new(text.right(), row.top() - 6.0));
        ui.scope_builder(egui::UiBuilder::new().max_rect(about), |ui| {
            ui.shrink_clip_rect(about);
            let name = RichText::new(&offer.name).strong().size(15.0);
            ui.add(egui::Label::new(name).truncate());
            ui.add(egui::Label::new(RichText::new(&offer.description).weak()).wrap())
                .on_hover_text(&offer.description);
        });
        let layout = egui::Layout::right_to_left(egui::Align::Center);
        let mut add = false;
        ui.scope_builder(
            egui::UiBuilder::new().max_rect(row).layout(layout),
            |ui| match &offer.templates {
                Err(e) => {
                    ui.label(
                        RichText::new(tr("Cannot be read")).color(ui.visuals().error_fg_color),
                    )
                    .on_hover_text(problem(e));
                }
                Ok(templates) => {
                    let have = templates.iter().all(|t| self.library.contains(t));
                    let title = if have {
                        tr("In the library")
                    } else {
                        tr("Add")
                    };
                    add = ui.add_enabled(!have, egui::Button::new(title)).clicked();
                    let inner: Vec<&str> = templates[..templates.len() - 1]
                        .iter()
                        .map(|t| t.name.as_str())
                        .collect();
                    if !inner.is_empty() {
                        let names = trf!("with {names}", names = inner.join(", "));
                        let rest = egui::Layout::left_to_right(egui::Align::Center);
                        ui.with_layout(rest, |ui| {
                            ui.add(egui::Label::new(RichText::new(names).weak()).truncate());
                        });
                    }
                }
            },
        );
        add
    }
}

fn heading(ui: &mut egui::Ui, online: &mut Online) {
    let row = Vec2::new(WIDTH, 30.0);
    let layout = egui::Layout::right_to_left(egui::Align::Center);
    ui.allocate_ui_with_layout(row, layout, |ui| {
        let field = egui::TextEdit::singleline(&mut online.search)
            .hint_text(tr("Search"))
            .desired_width(200.0)
            .margin(egui::Margin::symmetric(8, 5));
        let field = ui.add(field);
        // The first Escape empties the search, the next closes the window.
        if field.lost_focus() && ui.input(|i| i.key_pressed(Key::Escape)) {
            online.search.clear();
        }
        let rest = egui::Layout::left_to_right(egui::Align::Center);
        ui.with_layout(rest, |ui| {
            ui.label(RichText::new(tr("Templates online")).size(18.0).strong());
        });
    });
}

/// `content` in the middle of the room for the list.
fn middle(ui: &mut egui::Ui, content: impl FnOnce(&mut egui::Ui)) {
    let (rect, _) = ui.allocate_exact_size(Vec2::new(WIDTH, HEIGHT), Sense::hover());
    let layout = egui::Layout::top_down(egui::Align::Center);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect).layout(layout), |ui| {
        ui.add_space(HEIGHT * 0.4);
        content(ui);
    });
    ui.advance_cursor_after_rect(rect);
}
