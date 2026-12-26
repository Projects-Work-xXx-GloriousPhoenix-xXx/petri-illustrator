//! Headings and rows of the side panels.

use super::look;
use super::paint::Paint;
use eframe::egui;
use eframe::egui::{Color32, Pos2, Rect, Sense, Vec2};

/// The radius of the corners of a dropdown's list and of its first and last options.
const LIST_RADIUS: u8 = 4;

/// The style of a list of options that fill it edge to edge: no margin and no gap around them,
/// square corners inside and a small radius outside.
pub(crate) fn flush_list() -> egui::style::StyleModifier {
    egui::style::StyleModifier::new(|style| {
        style.spacing.menu_margin = egui::Margin::ZERO;
        style.spacing.item_spacing.y = 0.0;
        style.spacing.button_padding.y = 4.0;
        style.visuals.menu_corner_radius = egui::CornerRadius::same(LIST_RADIUS);
        let widgets = &mut style.visuals.widgets;
        for state in [
            &mut widgets.inactive,
            &mut widgets.hovered,
            &mut widgets.active,
            &mut widgets.open,
        ] {
            state.corner_radius = egui::CornerRadius::ZERO;
            state.expansion = 0.0;
        }
    })
}

/// A heading of a part of such a list, in line with the options under it.
pub(crate) fn list_heading(ui: &mut egui::Ui, title: &str) {
    ui.horizontal(|ui| {
        ui.add_space(ui.spacing().button_padding.x);
        ui.weak(title);
    });
}

/// A heading of a side section with an (i) beside it telling what the section is.
pub(crate) fn section_heading(ui: &mut egui::Ui, title: &str, about: &str) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(title).strong().size(15.0));
        let (rect, response) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        let ink = if response.hovered() {
            ui.visuals().strong_text_color()
        } else {
            ui.visuals().weak_text_color()
        };
        crate::icons::paint(ui.painter(), crate::icons::INFO, rect, ink);
        response.on_hover_text(about);
    });
}

/// A small frameless button in the colour of supporting text, as in "+ New · From object".
pub(crate) fn quiet_button(ui: &mut egui::Ui, enabled: bool, text: &str) -> egui::Response {
    // In a disabled scope when not enabled, so that its disabled hover text shows.
    ui.add_enabled_ui(enabled, |ui| {
        let font = egui::TextStyle::Button.resolve(ui.style());
        let galley = ui
            .painter()
            .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
        let size = galley.size() + Vec2::new(4.0, 2.0);
        let (rect, response) = ui.allocate_exact_size(size, Sense::click());
        response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, enabled, text));
        if ui.is_rect_visible(rect) {
            let visuals = ui.visuals();
            // Lit in the accent under the pointer, like the icons of the rows.
            let ink = if !enabled {
                visuals.weak_text_color()
            } else if response.hovered() {
                ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
                visuals.hyperlink_color
            } else {
                visuals.text_color()
            };
            ui.painter()
                .galley(rect.center() - galley.size() / 2.0, galley, ink);
        }
        response
    })
    .inner
}

/// The height of a row of a side list.
const ROW: f32 = 22.0;

/// A row of a side list: `text`, then `suffix` in weak text, indented by `depth` levels with a
/// `›` before a nested one; tinted when `selected`, lit when hovered.
pub(crate) fn list_row(
    ui: &mut egui::Ui,
    text: &str,
    suffix: &str,
    selected: bool,
    depth: usize,
) -> egui::Response {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(Vec2::new(width, ROW), Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let (fill, _, ink) = look(visuals, selected, response.hovered());
        let painter = ui.painter();
        painter.rect_filled(rect, 4.0, fill);
        #[expect(clippy::cast_precision_loss, reason = "a few levels deep")]
        let mut x = rect.left() + 6.0 + depth as f32 * 12.0;
        let font = egui::TextStyle::Body.resolve(ui.style());
        if depth > 0 {
            let mark = painter.text(
                Pos2::new(x, rect.center().y),
                egui::Align2::LEFT_CENTER,
                "›",
                font.clone(),
                visuals.weak_text_color(),
            );
            x = mark.right() + 4.0;
        }
        let shown = painter.text(
            Pos2::new(x, rect.center().y),
            egui::Align2::LEFT_CENTER,
            text,
            font.clone(),
            ink,
        );
        if !suffix.is_empty() {
            painter.text(
                Pos2::new(shown.right() + 6.0, rect.center().y),
                egui::Align2::LEFT_CENTER,
                suffix,
                font,
                visuals.weak_text_color(),
            );
        }
    }
    response
}

/// Icons at the right of a row of a side list while the pointer is on it (not buttons: plain
/// icons, lit under the pointer). Returns the one clicked.
pub(crate) fn row_icons(
    ui: &mut egui::Ui,
    row: Rect,
    id: egui::Id,
    icons: &[(Paint, &str)],
) -> Option<usize> {
    if !ui.rect_contains_pointer(row) {
        return None;
    }
    let mut clicked = None;
    let mut right = row.right() - 4.0;
    for (k, &(paint, hint)) in icons.iter().enumerate().rev() {
        let rect =
            Rect::from_center_size(Pos2::new(right - 8.0, row.center().y), Vec2::splat(16.0));
        right -= 20.0;
        let response = ui.interact(rect, id.with(k), Sense::click());
        let visuals = ui.visuals();
        // Only the icon itself lights up, in the accent, under the pointer.
        let ink = if response.hovered() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
            visuals.hyperlink_color
        } else {
            visuals.weak_text_color()
        };
        paint(ui.painter(), rect.shrink(1.0), ink);
        if response.on_hover_text(hint).clicked() {
            clicked = Some(k);
        }
    }
    clicked
}
