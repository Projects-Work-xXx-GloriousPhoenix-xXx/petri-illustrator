//! Pictures of templates that are in no net.

use eframe::egui::{self, Color32, ColorImage};
use petri_core::{Net, Template};

use crate::app::App;
use crate::export::Picture;

impl App {
    /// Template `name` of `templates` drawn: as the figures of a text, or as on the canvas.
    pub(super) fn template_picture(
        &mut self,
        ctx: &egui::Context,
        templates: &[Template],
        name: &str,
        textbook: bool,
    ) -> Option<Picture> {
        let index = templates.iter().position(|t| t.name == name)?;
        let mut document = Net::new("");
        document.templates = templates.to_vec();
        // What the canvas shows is put back after.
        let shown = (
            std::mem::replace(&mut self.net, templates[index].net.clone()),
            self.stash.replace(document),
            self.tab.replace(index),
            self.copies_from.take(),
        );
        let picture = self.picture(ctx, name, None, textbook, false);
        (self.net, self.stash, self.tab, self.copies_from) = shown;
        picture
    }
}

/// `image`, drawn dark on nothing, for a dark background: light becomes dark, hues stay.
pub(super) fn for_dark(image: &ColorImage) -> ColorImage {
    let turned = image.pixels().iter().map(|pixel| {
        let [r, g, b, a] = pixel.to_array().map(i32::from);
        let shift = a - r.max(g).max(b) - r.min(g).min(b);
        let turn = |c: i32| u8::try_from((c + shift).clamp(0, a)).unwrap_or(u8::MAX);
        Color32::from_rgba_premultiplied(turn(r), turn(g), turn(b), pixel.a())
    });
    ColorImage::new(image.resolution(), turned.collect())
}
