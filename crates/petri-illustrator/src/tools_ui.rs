//! The tool rail on the left of the canvas and the mode switch: drawn icons of what each tool
//! puts on the net, in the canvas's own shapes, instead of words.

use crate::i18n::{tr, trf};
use eframe::egui::{self, Color32, Painter, Pos2, Rect, Sense, Shape, Stroke, Vec2};

use crate::app::{App, Mode, Tool};

/// Paints an icon in a rect, in a colour.
pub(crate) type PaintFn = fn(&Painter, Rect, Color32);
type Paint = PaintFn;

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

/// An arrow cursor.
pub(crate) fn paint_select(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::SELECT, rect, ink);
}

/// A place with a token.
pub(crate) fn paint_place(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PLACE, rect, ink);
}

/// A transition: a bar.
pub(crate) fn paint_transition(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::TRANSITION, rect, ink);
}

/// An arc of `kind`, drawn as the canvas draws it, from bottom left to top right.
pub(crate) fn paint_arc(painter: &Painter, rect: Rect, ink: Color32, kind: &str, back: Color32) {
    let from = rect.left_bottom() + Vec2::new(1.0, -1.0);
    let to = rect.right_top() + Vec2::new(-1.0, 1.0);
    crate::canvas::draw_arc_line(
        painter,
        vec![from, to],
        (to - from).normalized(),
        kind,
        1,
        0.8,
        Stroke::new(1.6, ink),
        back,
    );
}

/// A Petri object: a dashed frame.
pub(crate) fn paint_object(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::OBJECT, rect, ink);
}

/// Arrange: a grid of four blocks.
pub(crate) fn paint_arrange(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::GRID, rect, ink);
}

/// The zoom: a magnifier.
pub(crate) fn paint_zoom(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::ZOOM, rect, ink);
}

/// Home: the view centred on the origin.
pub(crate) fn paint_home(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::HOME, rect, ink);
}

/// Edit: a pencil.
fn paint_edit(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PENCIL, rect, ink);
}

/// Token game: a hand, firing by hand.
fn paint_play(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::HAND, rect, ink);
}

/// Simulation: a play triangle.
fn paint_simulate(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PLAY, rect, ink);
}

/// Run: a play triangle.
pub(crate) fn paint_run(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PLAY, rect, ink);
}

/// Pause: two bars.
pub(crate) fn paint_pause(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PAUSE, rect, ink);
}

/// Step: a triangle against a bar.
pub(crate) fn paint_step(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::STEP, rect, ink);
}

/// Reset: a circular arrow.
pub(crate) fn paint_reset(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::RESET, rect, ink);
}

/// The corner radius of the mode switch and of each part's outer corners.
const SWITCH_RADIUS: u8 = 8;

/// One part of a segmented control, or a button of the top bar: an icon and a word, with no
/// frame of its own, padded 0.5 em by 1 em, filled edge to edge when hovered or chosen and
/// rounded only at `corners` (the outer ones of the control).
/// The parts of a segment and its size.
struct Measure {
    galley: std::sync::Arc<egui::Galley>,
    icon: Vec2,
    gap: f32,
    pad: Vec2,
    size: Vec2,
}

/// How a segment or button is laid out: its icon's size and its padding at the sides, in em
/// (above and below it is always 0.5 em).
#[derive(Clone, Copy)]
struct Look {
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
const FLOATING: Look = Look {
    icon: 1.2,
    side: 0.5,
};

/// Lays out a segment with `text` as `look` says: padding, an icon, a gap and the text.
fn measure(ui: &egui::Ui, text: &str, look: Look) -> Measure {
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

fn segment(
    ui: &mut egui::Ui,
    selected: bool,
    text: &str,
    paint: Paint,
    corners: egui::CornerRadius,
) -> egui::Response {
    segment_with_look(ui, selected, text, paint, corners, BAR)
}

/// A [`segment`] laid out as `look` says.
fn segment_with_look(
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

/// The radius of the corners of a dropdown's list and of its first and last options.
const LIST_RADIUS: u8 = 4;

/// A dropdown, drawn as an input box when added with [`field`], whose options fill its list
/// from edge to edge, as the parts of the mode switch fill it.
pub(crate) fn dropdown(id_salt: impl egui::AsIdSalt) -> egui::ComboBox<'static> {
    egui::ComboBox::from_id_salt(id_salt).popup_style(flush_list())
}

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
/// buttons beside it.
pub(crate) fn number(ui: &mut egui::Ui, field: egui::DragValue<'_>) -> egui::Response {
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
            let allowed = self.allows_objects();
            let group = icon_button(
                ui,
                false,
                editing && allowed && !self.selection.is_empty(),
                paint_object,
            )
            .on_hover_text(tr(
                "Make Petri object (Ctrl+G)\nPut the selected nodes into a new object",
            ))
            .on_disabled_hover_text(if allowed {
                tr("Make Petri object (Ctrl+G)\nSelect nodes first")
            } else {
                crate::app::no_objects()
            });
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

/// A plus: place an instance.
pub(crate) fn paint_plus(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::PLUS, rect, ink);
}

/// A warning, in amber: a pale one where the ink is light, on the dark theme.
pub(crate) fn paint_warning(painter: &Painter, rect: Rect, ink: Color32) {
    let amber = if ink.r() > 128 {
        Color32::from_rgb(255, 190, 60)
    } else {
        Color32::from_rgb(180, 95, 0)
    };
    crate::icons::paint(painter, crate::icons::WARNING, rect, amber);
}

/// A cross: remove.
pub(crate) fn paint_cross(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::CROSS, rect, ink);
}

/// A bookmark: keep in the library.
pub(crate) fn paint_bookmark(painter: &Painter, rect: Rect, ink: Color32) {
    crate::icons::paint(painter, crate::icons::BOOKMARK, rect, ink);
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

#[cfg(test)]
mod bar_tests {
    use super::*;

    /// Runs one frame of a top bar like the editor's, with `events`; returns whether the button
    /// at the right was clicked, and its rectangle.
    fn frame(ctx: &egui::Context, events: Vec<egui::Event>) -> (bool, Rect) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 600.0))),
            events,
            ..Default::default()
        };
        let mut clicked = false;
        let mut rect = Rect::NOTHING;
        let mut output = ctx.run_ui(input, |ui| {
            egui::Panel::top("bar").show(ui, |ui| {
                ui.horizontal(|ui| {
                    let _ = segment(ui, true, "Edit", paint_edit, egui::CornerRadius::ZERO);
                    ui.separator();
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let r = segment(ui, false, "", paint_plus, egui::CornerRadius::ZERO);
                        clicked = r.clicked();
                        rect = r.rect;
                    });
                });
            });
        });
        output.textures_delta.clear();
        (clicked, rect)
    }

    #[test]
    fn a_button_at_the_right_of_the_bar_is_clicked() {
        let ctx = egui::Context::default();
        let (_, rect) = frame(&ctx, Vec::new());
        let at = rect.center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = frame(&ctx, vec![egui::Event::PointerMoved(at)]);
        let _ = frame(&ctx, vec![press(true)]);
        let (clicked, _) = frame(&ctx, vec![press(false)]);
        assert!(clicked, "{rect:?}");
    }
    /// Clicks the middle of an action button, `enabled` or not; returns whether it was clicked
    /// and its height.
    fn click_action(enabled: bool) -> (bool, f32) {
        let ctx = egui::Context::default();
        let run = |events: Vec<egui::Event>| {
            let mut result = (false, Rect::NOTHING);
            let mut output = ctx.run_ui(
                egui::RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let r = action_button(ui, enabled, false, "Step", paint_step);
                    result = (r.clicked(), r.rect);
                },
            );
            output.textures_delta.clear();
            result
        };
        let (_, rect) = run(Vec::new());
        let at = rect.center();
        let press = |pressed| egui::Event::PointerButton {
            pos: at,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        };
        let _ = run(vec![egui::Event::PointerMoved(at)]);
        let _ = run(vec![press(true)]);
        let (clicked, _) = run(vec![press(false)]);
        (clicked, rect.height())
    }

    #[test]
    fn an_action_button_is_clicked_only_when_enabled() {
        assert!(click_action(true).0);
        assert!(!click_action(false).0);
    }

    #[test]
    fn a_floating_button_is_padded_alike_all_round() {
        let ctx = egui::Context::default();
        let mut found = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let canvas = Rect::from_min_size(Pos2::new(0.0, 0.0), Vec2::new(800.0, 600.0));
            let home = floating(ui, canvas, egui::Align2::RIGHT_TOP, "", paint_home).rect;
            let m = measure(ui, "Arrange", FLOATING);
            found.push((home, m.pad));
        });
        output.textures_delta.clear();
        let (home, pad) = found[0];
        assert!((home.width() - home.height()).abs() < 0.01, "{home:?}");
        assert!((pad.x - pad.y).abs() < 0.01, "{pad:?}");
    }

    #[test]
    fn an_action_button_is_as_high_as_the_mode_switch() {
        let ctx = egui::Context::default();
        let mut heights = (0.0, 0.0);
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            let switch = segment(ui, true, "Edit", paint_edit, egui::CornerRadius::ZERO);
            let action = action_button(ui, true, true, "Run", paint_run);
            heights = (switch.rect.height(), action.rect.height());
        });
        output.textures_delta.clear();
        assert!((heights.0 - heights.1).abs() < 0.01, "{heights:?}");
        assert!(click_action(true).1 > 0.0);
    }
}
