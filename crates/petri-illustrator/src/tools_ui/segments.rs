//! Segments, fields and buttons of the bars.

use super::lists::flush_list;
use super::paint::Paint;
use eframe::egui;
use eframe::egui::{Color32, Painter, Pos2, Rect, Sense, Stroke, Vec2};

/// The corner radius of the mode switch and of each part's outer corners.
pub(super) const SWITCH_RADIUS: u8 = 8;

/// One part of a segmented control, or a button of the top bar: an icon and a word, with no
/// frame of its own, padded 0.5 em by 1 em, filled edge to edge when hovered or chosen and
/// rounded only at `corners` (the outer ones of the control).
/// The parts of a segment and its size.
pub(super) struct Measure {
    pub(super) galley: std::sync::Arc<egui::Galley>,
    icon: Vec2,
    gap: f32,
    pub(super) pad: Vec2,
    pub(super) size: Vec2,
}

/// How a segment or button is laid out: its icon's size and its padding at the sides, in em
/// (above and below it is always 0.5 em).
#[derive(Clone, Copy)]
pub(super) struct Look {
    icon: f32,
    side: f32,
}

/// The segments and buttons of the bars.
const BAR: Look = Look {
    icon: 0.95,
    side: 1.0,
};

/// A button floating over the canvas: it stands alone, so its icon is a little larger, and it is
/// padded alike all round, so that one with only an icon is square.
pub(super) const FLOATING: Look = Look {
    icon: 1.2,
    side: 0.5,
};

/// Lays out a segment with `text` as `look` says: padding, an icon, a gap and the text.
pub(super) fn measure(ui: &egui::Ui, text: &str, look: Look) -> Measure {
    let font = egui::TextStyle::Button.resolve(ui.style());
    let em = font.size;
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), font, Color32::PLACEHOLDER);
    let icon = Vec2::splat((em * look.icon).round());
    // An icon alone has no gap after it.
    let gap = if text.is_empty() {
        0.0
    } else {
        (em * 0.4).round()
    };
    let pad = Vec2::new(em * look.side, em * 0.5);
    let size = Vec2::new(
        pad.x * 2.0 + icon.x + gap + galley.size().x,
        galley.size().y.max(icon.y) + pad.y * 2.0,
    );
    Measure {
        galley,
        icon,
        gap,
        pad,
        size,
    }
}

pub(super) fn segment(
    ui: &mut egui::Ui,
    selected: bool,
    text: &str,
    paint: Paint,
    corners: egui::CornerRadius,
) -> egui::Response {
    segment_with_look(ui, selected, text, paint, corners, BAR)
}

/// A [`segment`] laid out as `look` says.
pub(super) fn segment_with_look(
    ui: &mut egui::Ui,
    selected: bool,
    text: &str,
    paint: Paint,
    corners: egui::CornerRadius,
    look: Look,
) -> egui::Response {
    let Measure {
        galley,
        icon,
        gap,
        pad,
        size,
    } = measure(ui, text, look);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let accent = visuals.hyperlink_color;
        let (fill, ink) = if selected && !visuals.dark_mode {
            // On white a faded accent is too pale: the selection's own fill and ink.
            (visuals.selection.bg_fill, visuals.selection.stroke.color)
        } else if selected {
            (accent.gamma_multiply(0.22), accent)
        } else if response.hovered() {
            (accent.gamma_multiply(0.12), visuals.strong_text_color())
        } else {
            (Color32::TRANSPARENT, visuals.text_color())
        };
        let painter = ui.painter();
        painter.rect_filled(rect, corners, fill);
        paint_content(
            painter,
            rect,
            &Measure {
                galley,
                icon,
                gap,
                pad,
                size,
            },
            paint,
            ink,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// The icon and the text of a segment or button laid out as `m`, in `rect`, in `ink`.
fn paint_content(painter: &Painter, rect: Rect, m: &Measure, paint: Paint, ink: Color32) {
    let icon_rect = Rect::from_min_size(
        Pos2::new(rect.left() + m.pad.x, rect.center().y - m.icon.y / 2.0),
        m.icon,
    );
    paint(painter, icon_rect, ink);
    painter.galley(
        Pos2::new(
            icon_rect.right() + m.gap,
            rect.center().y - m.galley.size().y / 2.0,
        ),
        m.galley.clone(),
        ink,
    );
}

/// Makes the number fields of `ui` look like input boxes: the inside of a text box, a thin border
/// (darker when hovered or typed in) and small corners.
pub(crate) fn input_look(ui: &mut egui::Ui) {
    let visuals = ui.visuals_mut();
    let inside = visuals.extreme_bg_color;
    let border = visuals.widgets.noninteractive.bg_stroke;
    let hovered = visuals.widgets.hovered.bg_stroke;
    let typing = visuals.selection.stroke;
    let corners = egui::CornerRadius::same(4);
    for (state, stroke) in [
        (&mut visuals.widgets.inactive, border),
        (&mut visuals.widgets.hovered, hovered),
        (&mut visuals.widgets.active, typing),
        (&mut visuals.widgets.open, typing),
    ] {
        state.bg_fill = inside;
        state.weak_bg_fill = inside;
        state.bg_stroke = stroke;
        state.corner_radius = corners;
        state.expansion = 0.0;
    }
}

/// A dropdown, drawn as an input box when added with [`field`], whose options fill its list
/// from edge to edge, as the parts of the mode switch fill it.
pub(crate) fn dropdown(id_salt: impl egui::AsIdSalt) -> egui::ComboBox<'static> {
    egui::ComboBox::from_id_salt(id_salt)
        .popup_style(flush_list())
        .icon(|ui, rect, visuals, _| {
            chevron(ui.painter(), rect.center(), 0.25, visuals.fg_stroke.color);
        })
}

/// A section that opens and closes, with a mark as those of the dropdowns.
pub(crate) fn section(title: impl Into<egui::WidgetText>) -> egui::CollapsingHeader<'static> {
    egui::CollapsingHeader::new(title).icon(|ui, openness, response| {
        let ink = ui.style().interact(response).fg_stroke.color;
        let turn = 0.25 * openness;
        chevron(ui.painter(), response.rect.center(), turn, ink);
    })
}

/// A small angle pointing right, turned clockwise by `turn` of a full turn.
fn chevron(painter: &egui::Painter, at: egui::Pos2, turn: f32, ink: Color32) {
    let turn = egui::emath::Rot2::from_angle(turn * std::f32::consts::TAU);
    let points = [(-2.0, -4.0), (2.0, 0.0), (-2.0, 4.0)];
    let points = points.map(|(x, y)| at + turn * Vec2::new(x, y));
    painter.add(egui::Shape::line(points.to_vec(), Stroke::new(1.5, ink)));
}

/// Adds widgets with the look of input boxes (see [`input_look`]): for a dropdown, which holds a
/// value as a field does.
pub(crate) fn field<R>(ui: &mut egui::Ui, add: impl FnOnce(&mut egui::Ui) -> R) -> R {
    ui.scope(|ui| {
        input_look(ui);
        add(ui)
    })
    .inner
}

/// A small button that is only an icon, with no fill and no border: weak at rest, in the accent
/// under the pointer, as the icons of the side lists. `name` says what it does to a screen
/// reader.
pub(crate) fn quiet_icon(ui: &mut egui::Ui, paint: Paint, name: &str) -> egui::Response {
    let side = ui.spacing().interact_size.y;
    let (rect, response) = ui.allocate_exact_size(Vec2::splat(side), Sense::click());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, ui.is_enabled(), name));
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let ink = if response.hovered() {
            visuals.hyperlink_color
        } else {
            visuals.weak_text_color()
        };
        paint(
            ui.painter(),
            Rect::from_center_size(rect.center(), Vec2::splat(14.0)),
            ink,
        );
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}

/// A checkbox whose box has no grey fill: a thin border, in the accent under the pointer.
pub(crate) fn check(ui: &mut egui::Ui, value: &mut bool, text: &str) -> egui::Response {
    ui.scope(|ui| {
        let visuals = ui.visuals_mut();
        let border = visuals.widgets.noninteractive.bg_stroke;
        let accent = Stroke::new(border.width, visuals.hyperlink_color);
        for (state, stroke) in [
            (&mut visuals.widgets.inactive, border),
            (&mut visuals.widgets.hovered, accent),
            (&mut visuals.widgets.active, accent),
        ] {
            state.bg_fill = Color32::TRANSPARENT;
            state.bg_stroke = stroke;
            state.expansion = 0.0;
        }
        ui.checkbox(value, text)
    })
    .inner
}

/// A number field drawn as an input box (see [`input_look`]), so that it does not look like the
/// buttons beside it. Cleared (a click and Delete), it goes back to `base`.
pub(crate) fn number(ui: &mut egui::Ui, base: f64, field: egui::DragValue<'_>) -> egui::Response {
    boxed(
        ui,
        field.custom_parser(move |text| crate::numbers::parse_or(base, text)),
    )
}

/// The same for a count of things, which may be typed short: 250k.
pub(crate) fn count(ui: &mut egui::Ui, base: f64, field: egui::DragValue<'_>) -> egui::Response {
    let parse = move |text: &str| match text.trim() {
        "" => Some(base),
        text => crate::numbers::parse_count(text),
    };
    boxed(ui, field.custom_parser(parse))
}

fn boxed(ui: &mut egui::Ui, field: egui::DragValue<'_>) -> egui::Response {
    ui.scope(|ui| {
        input_look(ui);
        ui.add(field)
    })
    .inner
}

/// A button of the simulation and token game bars: an icon and a word, as high as the mode
/// switch. The `primary` one (Run) is filled with the selection's blue; the others have a thin
/// border and light up when hovered. A disabled one is drawn faded and does nothing.
pub(crate) fn action_button(
    ui: &mut egui::Ui,
    enabled: bool,
    primary: bool,
    text: &str,
    paint: Paint,
) -> egui::Response {
    let m = measure(ui, text, BAR);
    let sense = if enabled {
        Sense::click()
    } else {
        Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(m.size, sense);
    if ui.is_rect_visible(rect) {
        let visuals = ui.visuals();
        let hovered = enabled && response.hovered();
        let accent = visuals.hyperlink_color;
        let (mut fill, mut ink, stroke) = if primary {
            let (fill, ink) = if visuals.dark_mode {
                (accent.gamma_multiply(0.3), accent)
            } else {
                (visuals.selection.bg_fill, visuals.selection.stroke.color)
            };
            // Hovered, the fill goes a little towards the ink.
            let fill = if hovered {
                fill.lerp_to_gamma(ink, 0.15)
            } else {
                fill
            };
            (fill, ink, Stroke::NONE)
        } else if hovered {
            (
                accent.gamma_multiply(0.12),
                visuals.strong_text_color(),
                visuals.widgets.hovered.bg_stroke,
            )
        } else {
            (
                Color32::TRANSPARENT,
                visuals.text_color(),
                visuals.widgets.noninteractive.bg_stroke,
            )
        };
        if !enabled {
            fill = fill.gamma_multiply(0.4);
            ink = visuals.weak_text_color().gamma_multiply(0.7);
        }
        let painter = ui.painter();
        painter.rect(rect, SWITCH_RADIUS, fill, stroke, egui::StrokeKind::Inside);
        paint_content(painter, rect, &m, paint, ink);
    }
    if enabled && response.hovered() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    response
}
