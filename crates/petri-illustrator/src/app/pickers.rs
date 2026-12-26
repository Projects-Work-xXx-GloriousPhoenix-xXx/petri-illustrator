//! Pickers of the panel: kinds of arcs, places of labels, objects.

use crate::i18n::tr;
use crate::labels;
use eframe::egui;
use petri_core::{LabelPosition, Net, ObjectId};

/// One entry of an arc-kind list: a small drawing of the arc, then its name. Returns whether it
/// was clicked.
pub(crate) fn arc_kind_option(ui: &mut egui::Ui, selected: bool, kind: &str) -> bool {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::new(64.0, 20.0), egui::Sense::hover());
        let from = rect.left_center() + egui::vec2(2.0, 0.0);
        let to = rect.right_center() - egui::vec2(2.0, 0.0);
        crate::canvas::draw_arc_line(
            ui.painter(),
            vec![from, to],
            egui::Vec2::X,
            kind,
            1,
            0.9,
            egui::Stroke::new(1.4, ui.visuals().text_color()),
            ui.visuals().window_fill,
        );
        ui.selectable_label(selected, crate::i18n::kind(kind))
            .clicked()
    })
    .inner
}

/// A 3×3 grid of arrows with `auto` in the middle, as in diagram editors.
/// Names of the net's objects, by id.
/// The objects' names with the objects around them: `Bank.Cashier 3`.
pub(super) fn object_names(net: &Net) -> Vec<String> {
    (0..net.objects.len())
        .map(|i| net.object_path(ObjectId(u32::try_from(i).unwrap_or(u32::MAX))))
        .collect()
}

/// Choice of the object a node belongs to.
pub(super) fn object_picker(
    ui: &mut egui::Ui,
    salt: &str,
    objects: &[String],
    value: &mut Option<ObjectId>,
) {
    let current = value
        .and_then(|o| objects.get(o.0 as usize))
        .map_or(tr("none"), String::as_str);
    crate::tools_ui::field(ui, |ui| {
        crate::tools_ui::dropdown(salt)
            .selected_text(current)
            .show_ui(ui, |ui| {
                ui.selectable_value(value, None, tr("none"));
                for (i, name) in objects.iter().enumerate() {
                    let id = ObjectId(u32::try_from(i).unwrap_or(u32::MAX));
                    ui.selectable_value(value, Some(id), name);
                }
            });
    });
}

/// Picks where a node's name is drawn in `view`: that of the net has its own.
pub(super) fn view_label_picker(
    ui: &mut egui::Ui,
    view: petri_core::View,
    shared: &mut LabelPosition,
    layouts: &mut petri_core::Layouts,
) {
    if view == petri_core::View::Net {
        let mut own = layouts.net_label.unwrap_or(*shared);
        label_picker(ui, &mut own);
        layouts.net_label = (own != *shared).then_some(own);
    } else {
        label_picker(ui, shared);
    }
}

pub(crate) fn label_picker(ui: &mut egui::Ui, value: &mut LabelPosition) {
    const CELL: egui::Vec2 = egui::Vec2::new(30.0, 22.0);
    ui.vertical(|ui| {
        ui.spacing_mut().item_spacing = egui::Vec2::splat(2.0);
        for row in labels::PICKER {
            ui.horizontal(|ui| {
                for position in row {
                    let (rect, response) = ui.allocate_exact_size(CELL, egui::Sense::click());
                    if response.clicked() {
                        *value = position;
                    }
                    let selected = *value == position;
                    let visuals = ui.style().interact_selectable(&response, selected);
                    if selected || response.hovered() {
                        ui.painter()
                            .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
                    }
                    let color = visuals.fg_stroke.color;
                    match labels::direction(position) {
                        Some(dir) => {
                            let (icon, quarters) = picker_arrow(dir);
                            let square = egui::Rect::from_center_size(
                                rect.center(),
                                egui::Vec2::splat(16.0),
                            );
                            crate::icons::paint_turned(ui.painter(), icon, square, color, quarters);
                        }
                        None => {
                            ui.painter().text(
                                rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "A",
                                egui::FontId::proportional(13.0),
                                color,
                            );
                        }
                    }
                    response.on_hover_text(labels::describe(position));
                }
            });
        }
    });
}

/// The arrow icon for a label direction (a unit step: -1, 0 or 1 on each axis) and how many
/// quarter turns clockwise it takes: the straight arrow points up, the diagonal one up and right.
pub(super) fn picker_arrow(dir: egui::Vec2) -> (crate::icons::Icon, usize) {
    let diagonal = dir.x != 0.0 && dir.y != 0.0;
    let icon = if diagonal {
        crate::icons::ARROW_DIAGONAL
    } else {
        crate::icons::ARROW
    };
    // Clockwise from up (or up and right): up, right, down, left.
    #[expect(clippy::cast_possible_truncation, reason = "-1, 0 or 1")]
    let step = (
        dir.x.signum() as i8 * i8::from(dir.x != 0.0),
        dir.y.signum() as i8 * i8::from(dir.y != 0.0),
    );
    let quarters = match step {
        (0 | 1, -1) => 0,
        (1, 0 | 1) => 1,
        (0 | -1, 1) => 2,
        _ => 3,
    };
    (icon, quarters)
}
