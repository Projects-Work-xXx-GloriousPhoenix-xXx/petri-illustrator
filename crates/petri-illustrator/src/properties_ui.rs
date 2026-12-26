//! The parts of the properties panel: a header with the element's icon, kind and name, and
//! groups of fields under small titles, their labels in one column.

use eframe::egui::{self, Color32, FontId, Painter, Rect, Sense, Stroke, Vec2};

/// Width of the labels' column, the same in every group so that the fields line up.
const LABEL_WIDTH: f32 = 92.0;
/// Side of the icon's tile in the header.
const TILE: f32 = 38.0;

/// The header of the panel: the element's icon on a tile in the accent colour, its kind in small
/// letters and its name below.
pub(crate) fn header(
    ui: &mut egui::Ui,
    kind: &str,
    name: &str,
    paint: impl FnOnce(&Painter, Rect, Color32),
) {
    let accent = ui.visuals().selection.stroke.color;
    let strong = ui.visuals().strong_text_color();
    let weak = ui.visuals().weak_text_color();
    let width = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(width, TILE), Sense::hover());
    let painter = ui.painter_at(rect);
    let tile = Rect::from_min_size(rect.min, Vec2::splat(TILE));
    painter.rect_filled(tile, 8.0, accent.gamma_multiply(0.18));
    paint(&painter, tile.shrink(9.0), accent);
    let left = tile.max.x + 10.0;
    let room = (rect.max.x - left).max(0.0);
    let kind = painter.layout(kind.to_uppercase(), FontId::proportional(10.5), weak, room);
    let name = elided(&painter, name, FontId::proportional(17.0), strong, room);
    let gap = 2.0;
    let top = rect.center().y - (kind.size().y + gap + name.size().y) / 2.0;
    let kind_height = kind.size().y;
    painter.galley(egui::pos2(left, top), kind, weak);
    painter.galley(egui::pos2(left, top + kind_height + gap), name, strong);
    ui.add_space(4.0);
}

/// `text` on one line, cut with … if it is wider than `room`.
fn elided(
    painter: &Painter,
    text: &str,
    font: FontId,
    color: Color32,
    room: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font, color);
    job.wrap = egui::text::TextWrapping::truncate_at_width(room);
    painter.layout_job(job)
}

/// The small title of a group of fields.
pub(crate) fn title(ui: &mut egui::Ui, title: &str) {
    ui.add_space(8.0);
    ui.label(
        egui::RichText::new(title.to_uppercase())
            .size(10.5)
            .color(ui.visuals().weak_text_color()),
    );
    ui.add_space(2.0);
}

/// A group of fields under a small title. `add` fills a two-column grid: a label, then its field,
/// then `end_row`. `owner` (the kind of element) keeps apart groups of the same title shown at
/// once, such as the net's and a transition's *General*.
pub(crate) fn group(ui: &mut egui::Ui, owner: &str, title: &str, add: impl FnOnce(&mut egui::Ui)) {
    self::title(ui, title);
    egui::Grid::new(("properties-group", owner, title))
        .num_columns(2)
        .min_col_width(LABEL_WIDTH)
        .spacing([8.0, 6.0])
        .show(ui, add);
}

/// The net: a place and a transition joined by an arc.
pub(crate) fn paint_net(painter: &Painter, rect: Rect, ink: Color32) {
    let stroke = Stroke::new(1.6, ink);
    let r = rect.height() * 0.22;
    let place = egui::pos2(rect.left() + r + 1.0, rect.center().y);
    painter.circle_stroke(place, r, stroke);
    let bar = Rect::from_center_size(
        egui::pos2(rect.right() - 3.0, rect.center().y),
        Vec2::new(4.0, rect.height() * 0.7),
    );
    painter.rect_filled(bar, 1.0, ink);
    painter.line_segment(
        [
            egui::pos2(place.x + r, place.y),
            egui::pos2(bar.left() - 1.0, place.y),
        ],
        stroke,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_name_is_cut_to_the_header() {
        let ctx = egui::Context::default();
        let mut widths = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let galley = elided(
                ui.painter(),
                &"Transition with a very long name ".repeat(4),
                FontId::proportional(17.0),
                Color32::WHITE,
                120.0,
            );
            widths.push(galley.size().x);
        });
        output.textures_delta.clear();
        assert!(widths[0] <= 120.5, "{widths:?}");
    }
}
