//! The tool rail on the left of the canvas and the mode switch: drawn icons of what each tool
//! puts on the net, in the canvas's own shapes, instead of words.

mod lists;
mod paint;
mod segments;

#[cfg(test)]
mod bar_tests;

use crate::app::{App, Mode, Tool};
use crate::i18n::{tr, trf};
use eframe::egui;
use eframe::egui::{Color32, Painter, Rect, Sense, Shape, Stroke, Vec2};
use paint::{Paint, paint_edit, paint_play, paint_simulate};
use segments::{FLOATING, SWITCH_RADIUS, measure, segment, segment_with_look};

pub(crate) use lists::{
    flush_list, list_heading, list_row, quiet_button, row_icons, section_heading,
};
pub(crate) use paint::{
    PaintFn, paint_arc, paint_arrange, paint_bookmark, paint_cross, paint_export, paint_home,
    paint_object, paint_pause, paint_place, paint_plus, paint_reset, paint_run, paint_select,
    paint_step, paint_step_back, paint_swap, paint_transition, paint_warning, paint_zoom,
};
pub(crate) use segments::{
    action_button, check, count, dropdown, field, number, quiet_icon, section,
};

/// Fill, border and ink of a button: chosen (an accent tint), hovered or at rest.
fn look(visuals: &egui::Visuals, selected: bool, hovered: bool) -> (Color32, Stroke, Color32) {
    let accent = visuals.hyperlink_color;
    if selected {
        (
            accent.gamma_multiply(0.14),
            Stroke::new(1.0, accent.gamma_multiply(0.7)),
            accent,
        )
    } else if hovered {
        (
            visuals.widgets.hovered.weak_bg_fill,
            visuals.widgets.hovered.bg_stroke,
            visuals.strong_text_color(),
        )
    } else {
        (
            Color32::TRANSPARENT,
            visuals.widgets.noninteractive.bg_stroke,
            visuals.text_color(),
        )
    }
}

/// The side of a tool button.
pub(crate) const BUTTON: f32 = 36.0;

/// The gap between the rail's buttons and its edges.
pub(crate) const RAIL_GAP: i8 = 6;

/// A square button with an icon painted by `paint` in its rect, in the colour it is given.
fn icon_button(
    ui: &mut egui::Ui,
    selected: bool,
    enabled: bool,
    paint: impl FnOnce(&Painter, Rect, Color32),
) -> egui::Response {
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(BUTTON), sense);
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let (fill, stroke, ink) = look(visuals, selected, response.hovered() && enabled);
        let ink = if enabled {
            ink
        } else {
            visuals.weak_text_color()
        };
        let painter = ui.painter();
        painter.rect(
            rect.shrink(1.0),
            7.0,
            fill,
            stroke,
            egui::StrokeKind::Inside,
        );
        paint(painter, rect.shrink(9.0), ink);
    }
    response
}

impl App {
    /// The switch between editing, the token game and the simulation.
    pub(crate) fn mode_switch(&mut self, ui: &mut egui::Ui) {
        // One control with three parts; the chosen part is tinted.
        // As one block: a single border, no gap inside it, the parts side by side.
        let border = Stroke::new(
            1.0,
            ui.visuals()
                .widgets
                .inactive
                .fg_stroke
                .color
                .gamma_multiply(0.5),
        );
        let frame = egui::Frame::new()
            .stroke(border)
            .corner_radius(SWITCH_RADIUS)
            .inner_margin(0.0);
        frame.show(ui, |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.horizontal(|ui| {
                let modes: [(Mode, &str, &str, Paint); 3] = [
                    (
                        Mode::Edit,
                        tr("Edit"),
                        tr("Draw and change the net"),
                        paint_edit,
                    ),
                    (
                        Mode::Play,
                        tr("Token game"),
                        tr("Fire transitions by hand, starting from the initial marking"),
                        paint_play,
                    ),
                    (
                        Mode::Simulate,
                        tr("Simulation"),
                        tr("Run the net in model time, with delays and statistics"),
                        paint_simulate,
                    ),
                ];
                let r = SWITCH_RADIUS - 1;
                for (k, (mode, text, hint, paint)) in modes.into_iter().enumerate() {
                    let corners = match k {
                        0 => egui::CornerRadius {
                            nw: r,
                            sw: r,
                            ne: 0,
                            se: 0,
                        },
                        2 => egui::CornerRadius {
                            nw: 0,
                            sw: 0,
                            ne: r,
                            se: r,
                        },
                        _ => egui::CornerRadius::ZERO,
                    };
                    let key = crate::app::MODE_SHORTCUTS
                        .iter()
                        .find(|(m, _)| *m == mode)
                        .map(|(_, s)| ui.ctx().format_shortcut(s))
                        .unwrap_or_default();
                    if segment(ui, self.mode == mode, text, paint, corners)
                        .on_hover_text(format!("{hint} ({key})"))
                        .clicked()
                    {
                        self.set_mode(mode);
                    }
                }
            });
        });
    }

    /// The column of tools on the left of the canvas, while editing.
    pub(crate) fn tool_rail(&mut self, ui: &mut egui::Ui) {
        ui.add_space(2.0);
        ui.vertical_centered(|ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            let back = ui.visuals().window_fill;
            for tool in Tool::ALL {
                let kind = self.arc_kind;
                let response = icon_button(ui, self.tool == tool, true, |p, r, ink| match tool {
                    Tool::Select => paint_select(p, r, ink),
                    Tool::Place => paint_place(p, r, ink),
                    Tool::Transition => paint_transition(p, r, ink),
                    Tool::Arc => paint_arc(p, r, ink, kind, back),
                });
                let hover = format!("{} ({})\n{}", tool.label(), tool.key().name(), tool.hint());
                if tool == Tool::Arc {
                    self.arc_kind_picker(ui, &response);
                }
                if response.on_hover_text(hover).clicked() {
                    self.tool = tool;
                    self.arc_from = None;
                    self.status = None;
                }
            }
            // A thin line between the tools and the actions, with the same gaps.
            let (line, _) = ui.allocate_exact_size(Vec2::new(BUTTON, 1.0), Sense::hover());
            ui.painter().hline(
                line.x_range().shrink(6.0),
                line.center().y,
                ui.visuals().widgets.noninteractive.bg_stroke,
            );
            let editing = self.mode == Mode::Edit;
            // Not where there are no objects: only a Petri net.
            let refused = self.no_objects_here();
            let group = icon_button(
                ui,
                false,
                editing && refused.is_none() && !self.selection.is_empty(),
                paint_object,
            )
            .on_hover_text(tr(
                "Make Petri object (Ctrl+G)\nPut the selected nodes into a new object",
            ))
            .on_disabled_hover_text(
                refused.unwrap_or(tr("Make Petri object (Ctrl+G)\nSelect nodes first")),
            );
            if group.clicked() {
                self.make_object();
            }
        });
    }

    /// The kind of the next arc: a small triangle in the corner of the Arc tool (or a right
    /// click on it) opens the list of kinds.
    fn arc_kind_picker(&mut self, ui: &mut egui::Ui, arc: &egui::Response) {
        let corner = Rect::from_min_size(
            arc.rect.right_bottom() - Vec2::splat(14.0),
            Vec2::splat(14.0),
        );
        let response = ui.interact(corner, egui::Id::unique("arc-kind-corner"), Sense::click());
        let visuals = ui.visuals();
        let ink = if response.hovered() {
            visuals.strong_text_color()
        } else {
            visuals.weak_text_color()
        };
        let c = corner.center() + Vec2::new(-1.0, -1.0);
        ui.painter().add(Shape::convex_polygon(
            vec![
                c + Vec2::new(-3.5, -1.5),
                c + Vec2::new(3.5, -1.5),
                c + Vec2::new(0.0, 2.5),
            ],
            ink,
            Stroke::NONE,
        ));
        let response = response.on_hover_text(trf!(
            "Kind of the next arc: {arc_kind}. Click to choose another (or right-click the tool).",
            arc_kind = crate::i18n::kind(self.arc_kind)
        ));
        let kinds: Vec<&'static str> = self.registry.ids().collect();
        let mut choose = |ui: &mut egui::Ui, kinds: &[&'static str]| {
            for &kind in kinds {
                if crate::app::arc_kind_option(ui, self.arc_kind == kind, kind) {
                    self.arc_kind = kind;
                    self.tool = Tool::Arc;
                    ui.close();
                }
            }
        };
        egui::Popup::menu(&response).show(|ui| choose(ui, &kinds));
        egui::Popup::context_menu(arc).show(|ui| choose(ui, &kinds));
    }
}

/// A button floating over the canvas, in `corner` of `canvas` with the same margin from both
/// edges: on a panel-coloured plate with a thin border, so it reads over the grid and the net.
pub(crate) fn floating(
    ui: &mut egui::Ui,
    canvas: Rect,
    corner: egui::Align2,
    text: &str,
    paint: Paint,
) -> egui::Response {
    const MARGIN: f32 = 8.0;
    let size = measure(ui, text, FLOATING).size;
    let rect = corner.align_size_within_rect(size, canvas.shrink(MARGIN));
    let visuals = ui.visuals();
    ui.painter().rect(
        rect,
        SWITCH_RADIUS,
        visuals.panel_fill,
        visuals.widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        segment_with_look(
            ui,
            false,
            text,
            paint,
            egui::CornerRadius::same(SWITCH_RADIUS),
            FLOATING,
        )
    })
    .inner
}
