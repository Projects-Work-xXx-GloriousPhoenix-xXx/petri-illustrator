//! The net canvas: drawing, pan and zoom, and the mouse and keyboard tools.

mod connect;
mod frames;
mod grab;
mod keys;
mod lines;
mod node_labels;
mod nodes;
mod parameter_names;
mod pointer;
mod rings;

#[cfg(test)]
mod firings_tests;

#[cfg(test)]
mod key_tests;

#[cfg(test)]
mod wheel_tests;

#[cfg(test)]
mod link_tests;

use crate::app::{App, Mode, Tool};
use crate::diagram;
use crate::diagram::Node;
use crate::geometry::PLACE_RADIUS;
use crate::i18n::tr;
use crate::links::Drawing;
use eframe::egui;
use eframe::egui::{Align2, Color32, FontId, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2};
use frames::{draw_grid, draw_origin};

pub(crate) use lines::draw_arc_line;
pub(crate) use node_labels::delay_text;

/// Grid line spacing and snapping step, in diagram units.
const GRID: f32 = 20.0;

/// What is dragged goes by steps of this.
pub(crate) const SNAP: f32 = 10.0;

pub(crate) const MIN_ZOOM: f32 = 0.2;

const MAX_ZOOM: f32 = 5.0;

/// How close the pointer must be to pick a node or an arc, in screen pixels.
const PICK_DISTANCE: f32 = 6.0;

/// Pan and zoom: `screen = canvas origin + pan + diagram × zoom`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct View {
    pub(crate) pan: Vec2,
    pub(crate) zoom: f32,
}

impl Default for View {
    fn default() -> Self {
        Self {
            pan: Vec2::new(300.0, 250.0),
            zoom: 1.0,
        }
    }
}

impl View {
    /// Zooms (Ctrl+scroll) about the pointer and scrolls, with the pointer over `response`.
    pub(crate) fn zoom_and_scroll(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let Some(hover) = response.hover_pos() else {
            return;
        };
        let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
        if zoom != 1.0 {
            // Keep the point under the pointer in place.
            let origin = response.rect.min;
            let anchor = (hover - origin - self.pan) / self.zoom;
            self.zoom = (self.zoom * zoom).clamp(MIN_ZOOM, MAX_ZOOM);
            self.pan = hover - origin - anchor * self.zoom;
        } else {
            self.pan += scroll;
        }
    }
}

/// A mouse drag in progress.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Drag {
    Pan,
    /// Moving the selected nodes (their start positions are in `App::moving`). `grabbed` is the
    /// node under the pointer and `origin` where the drag started, in diagram units.
    Move {
        grabbed: Node,
        origin: Pos2,
    },
    Arc {
        from: Node,
    },
    /// Moving a point an arc bends at.
    Bend {
        arc: usize,
        bend: usize,
    },
    /// Moving the end of an arc along the edge of the node there: its target, or else its source.
    End {
        arc: usize,
        target: bool,
    },
    /// Moving the parts of links' lines in `App::link_drag`.
    Link,
    /// Stretching the box of a folded object by its edges.
    Resize {
        object: petri_core::ObjectId,
        edges: crate::links::Edges,
    },
    /// Selecting with a box from `origin`; `adding` keeps what was selected before.
    Select {
        origin: Pos2,
        adding: bool,
    },
}

/// Converts between diagram and screen coordinates for one frame.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Transform {
    pub(crate) origin: Pos2,
    pub(crate) view: View,
}

impl Transform {
    pub(crate) fn to_screen(self, p: Pos2) -> Pos2 {
        self.origin + self.view.pan + p.to_vec2() * self.view.zoom
    }

    pub(crate) fn to_diagram(self, p: Pos2) -> Pos2 {
        ((p - self.origin - self.view.pan) / self.view.zoom).to_pos2()
    }

    pub(crate) fn scale(self, length: f32) -> f32 {
        length * self.view.zoom
    }
}

/// Colours of the canvas, taken from the current egui theme.
pub(crate) struct Palette {
    pub(crate) background: Color32,
    pub(crate) grid: Color32,
    pub(crate) ink: Color32,
    /// Fill of a transition bar that is not highlighted.
    pub(crate) bar: Color32,
    /// Whether a bar that is not highlighted gets an outline in `ink`.
    pub(crate) bar_outlined: bool,
    pub(crate) node_fill: Color32,
    pub(crate) accent: Color32,
    pub(crate) enabled: Color32,
    pub(crate) preferred: Color32,
    pub(crate) weak: Color32,
}

impl Palette {
    /// Black on white, as in the coursework figures.
    fn textbook() -> Self {
        Self {
            background: Color32::WHITE,
            grid: Color32::TRANSPARENT,
            ink: Color32::BLACK,
            bar: Color32::BLACK,
            bar_outlined: false,
            node_fill: Color32::WHITE,
            accent: Color32::BLACK,
            enabled: Color32::BLACK,
            preferred: Color32::BLACK,
            weak: Color32::from_gray(0x33),
        }
    }

    pub(crate) fn new(visuals: &egui::Visuals) -> Self {
        let dark = visuals.dark_mode;
        Self {
            background: visuals.extreme_bg_color,
            grid: if dark {
                Color32::from_white_alpha(10)
            } else {
                Color32::from_black_alpha(22)
            },
            ink: visuals.strong_text_color(),
            // In the dark theme a bar is drawn like a place: the same fill, outlined in ink.
            bar: if dark {
                visuals.window_fill
            } else {
                visuals.strong_text_color()
            },
            bar_outlined: dark,
            node_fill: visuals.window_fill,
            accent: visuals.selection.stroke.color,
            enabled: Color32::from_rgb(60, 170, 100),
            preferred: Color32::from_rgb(90, 220, 130),
            weak: visuals.weak_text_color(),
        }
    }
}

impl App {
    pub(crate) fn canvas(&mut self, ui: &mut egui::Ui) {
        let (response, painter) = ui.allocate_painter(ui.available_size(), Sense::click_and_drag());
        let rect = response.rect;
        let palette = Palette::new(ui.visuals());
        painter.rect_filled(rect, 0.0, palette.background);

        if self.fit_requested {
            self.fit_to(rect);
            self.fit_requested = false;
        }
        if self.home_requested {
            self.view.pan = rect.size() / 2.0;
            self.home_requested = false;
        }
        self.view.zoom_and_scroll(ui, &response);
        let tf = Transform {
            origin: rect.min,
            view: self.view,
        };
        let pointer = response.hover_pos().map(|p| tf.to_diagram(p));
        let tolerance = PICK_DISTANCE / self.view.zoom;
        self.canvas_center = Some(tf.to_diagram(rect.center()));
        // A template dragged from the Templates panel and dropped here.
        if let Some(template) = response.dnd_release_payload::<crate::templates_ui::TemplateDrag>()
            && let Some(at) = pointer
        {
            self.place_dragged(*template, at);
        }

        self.keyboard(ui, rect, pointer);
        self.pointer(ui, &response, tf, tolerance);
        self.context_menu(&response);

        // Recompute after the edits above, so the frame shows the new state.
        self.check_repeats();
        let paths = diagram::arc_paths(&self.net);
        let hovered = pointer.and_then(|p| diagram::node_at(&self.net, p, tolerance));

        let frames = diagram::frames(&self.net);
        let links = crate::links::drawing(&self.net, &frames);
        let painter = painter.with_clip_rect(rect);
        let lines = self.lines(&paths, &links, hovered);
        draw_grid(&painter, rect, tf, &palette);
        draw_origin(&painter, rect, tf, &palette);
        self.draw_frames(&painter, tf, &frames, &palette, false, &[], None);
        self.draw_arcs_of_copies(&painter, tf, &palette);
        self.draw_arcs(&painter, tf, &paths, &lines.arcs, &palette);
        self.draw_frames(&painter, tf, &frames, &palette, true, &links.ports, None);
        self.draw_links(&painter, tf, &lines.links, &palette, None);
        self.draw_crossings(&painter, tf, &lines, &palette);
        let free = pointer.filter(|_| hovered.is_none());
        self.draw_crossing_rings(&painter, tf, &lines, free, &palette);
        self.draw_ports(&painter, tf, &links.ports, &palette, None);
        self.draw_link_ends(&painter, tf, &links, pointer, &palette);
        self.draw_box_corners(&painter, tf, &frames, &palette);
        self.draw_arc_preview(&painter, tf, &links, pointer, &palette);
        self.draw_gaps(&painter, tf, &palette, None);
        self.draw_nodes(&painter, tf, hovered, &palette);
        self.draw_arc_ends(&painter, tf, &paths, &palette);
        let labels = self.draw_labels(&painter, tf, &paths, &palette, None);
        self.draw_arc_colours(&painter, tf, &paths, &labels, &palette);
        self.draw_repeats(&painter, tf, &labels, &palette);
        if let (Some(Drag::Select { origin, .. }), Some(pointer)) = (self.drag, pointer) {
            let area = Rect::from_two_pos(tf.to_screen(origin), tf.to_screen(pointer));
            painter.rect(
                area,
                0.0,
                palette.accent.gamma_multiply(0.12),
                Stroke::new(1.0, palette.accent),
                StrokeKind::Inside,
            );
        }
        if self.net.places.is_empty() && self.net.transitions.is_empty() {
            // Below the middle, clear of the origin's sight when it is there.
            painter.text(
                rect.center() + Vec2::new(0.0, 48.0),
                Align2::CENTER_CENTER,
                if self.can_draw() {
                    tr("Empty net. Choose Place (P) or Transition (T) and click here.")
                } else {
                    crate::app::only_shown()
                },
                FontId::proportional(15.0),
                palette.weak,
            );
        }
        let edges = match self.drag {
            Some(Drag::Resize { edges, .. }) => Some(edges),
            None if self.mode == Mode::Edit && self.tool == Tool::Select => (pointer)
                .filter(|&p| links.ends_at_port(p, tolerance).is_empty())
                .and_then(|p| self.grab_edge(&frames, p, tolerance, None))
                .and_then(|drag| match drag {
                    Drag::Resize { edges, .. } => Some(edges),
                    _ => None,
                }),
            _ => None,
        };
        if let Some(edges) = edges {
            ui.ctx().set_cursor_icon(match edges {
                [_, 0] => egui::CursorIcon::ResizeHorizontal,
                [0, _] => egui::CursorIcon::ResizeVertical,
                [x, y] if x == y => egui::CursorIcon::ResizeNwSe,
                _ => egui::CursorIcon::ResizeNeSw,
            });
        } else if hovered.is_some() || self.drag.is_some() {
            ui.ctx().set_cursor_icon(match self.drag {
                Some(Drag::Pan) => egui::CursorIcon::Grabbing,
                Some(
                    Drag::Move { .. }
                    | Drag::Link
                    | Drag::Bend { .. }
                    | Drag::End { .. }
                    | Drag::Resize { .. },
                ) => egui::CursorIcon::Grabbing,
                Some(Drag::Arc { .. }) => egui::CursorIcon::Crosshair,
                Some(Drag::Select { .. }) => egui::CursorIcon::Crosshair,
                None if self.mode == Mode::Play => egui::CursorIcon::PointingHand,
                None => egui::CursorIcon::Grab,
            });
        }
        self.canvas_controls(ui, rect);
        self.arc_wheel(ui);
    }

    /// The buttons of the view, over the canvas's corners: Arrange at the top left, the origin
    /// at the top right, the zoom (a click fits the net) at the bottom right.
    fn canvas_controls(&mut self, ui: &mut egui::Ui, rect: Rect) {
        use crate::tools_ui::{floating, paint_arrange, paint_home, paint_zoom};
        let mut changed = false;
        if self.mode == Mode::Edit {
            let label = if self.selection.is_empty() {
                tr("Arrange")
            } else {
                tr("Arrange selection")
            };
            let arrange =
                floating(ui, rect, Align2::LEFT_TOP, label, paint_arrange).on_hover_text(tr(
                    "Lay the nodes out along the flow, on the grid (Ctrl+L); with a selection, \
                     only the selected ones",
                ));
            if arrange.clicked() {
                self.arrange();
                changed = true;
            }
        }
        let home = floating(ui, rect, Align2::RIGHT_TOP, "", paint_home)
            .on_hover_text(tr("The origin of the grid to the middle of the canvas (H)"));
        if home.clicked() {
            self.view.pan = rect.size() / 2.0;
            changed = true;
        }
        changed |= self.colours_switch(ui, rect, home.rect);
        let zoom_text = format!("{:.0}%", self.view.zoom * 100.0);
        let zoom = floating(ui, rect, Align2::RIGHT_BOTTOM, &zoom_text, paint_zoom)
            .on_hover_text(tr("Fit the net to the window (F)"));
        if zoom.clicked() {
            self.fit_to(rect);
            changed = true;
        }
        changed |= self.loose_sign(ui, rect);
        if changed {
            // The canvas was drawn before the click: draw it again with the new view.
            ui.ctx().request_repaint();
        }
    }

    fn fit_to(&mut self, rect: Rect) {
        if self.net.places.is_empty() && self.net.transitions.is_empty() {
            self.view = View::default();
            return;
        }
        let mut bounds = Rect::NOTHING;
        for node in diagram::nodes(&self.net) {
            bounds.extend_with(node.position(&self.net));
        }
        for frame in diagram::frames(&self.net) {
            if diagram::rings::in_ring(&self.net, frame.object) {
                let under = if frame.collapsed { 0.0 } else { 20.0 };
                bounds.extend_with(frame.rect.center_bottom() + Vec2::new(0.0, under));
            }
        }
        if self.net.view != petri_core::View::Net {
            for bend in (self.net.places.iter()).flat_map(|p| &p.line.route(self.net.view).bends) {
                bounds.extend_with(Pos2::new(bend[0], bend[1]));
            }
        }
        let bounds = bounds.expand(PLACE_RADIUS + 40.0);
        let zoom = (rect.width() / bounds.width())
            .min(rect.height() / bounds.height())
            .clamp(MIN_ZOOM, 2.0);
        self.view.zoom = zoom;
        self.view.pan = rect.size() / 2.0 - bounds.center().to_vec2() * zoom;
    }

    /// Lines from reference places to the places they stand for, for the selected or hovered
    /// ones (either end), so that a link across objects can be seen.
    /// A picture of the net shown, in the light theme and without the selection, cut to
    /// `crop` (diagram units) if given.
    ///
    /// In the `textbook` style (as the coursework figures): black on white, places shared with
    /// other objects shaded, parameters in italics, and frames of objects only if `frames`.
    pub(crate) fn picture(
        &mut self,
        ctx: &egui::Context,
        name: impl Into<String>,
        crop: Option<Rect>,
        textbook: bool,
        frames: bool,
    ) -> Option<crate::export::Picture> {
        let selection = std::mem::take(&mut self.selection);
        let (drag, arc_from, mode) = (self.drag.take(), self.arc_from.take(), self.mode);
        self.mode = Mode::Edit;
        self.textbook = textbook;
        let palette = if textbook {
            Palette::textbook()
        } else {
            Palette::new(&egui::Visuals::light())
        };
        let tf = Transform {
            origin: Pos2::ZERO,
            view: View {
                pan: Vec2::ZERO,
                zoom: 1.0,
            },
        };
        let paths = diagram::arc_paths(&self.net);
        let boxes = if frames {
            diagram::frames(&self.net)
        } else {
            Vec::new()
        };
        let mut texts = Vec::new();
        // With the frames, the links between objects: a dashed line from each reference place
        // to its place.
        let show_links = std::mem::replace(&mut self.show_links, true);
        let links = if frames {
            crate::links::drawing(&self.net, &boxes)
        } else {
            Drawing::default()
        };
        let lines = self.lines(&paths, &links, None);
        let picture = crate::export::Picture::capture(ctx, name, crop, |painter| {
            self.draw_frames(painter, tf, &boxes, &palette, false, &[], Some(&mut texts));
            if frames {
                self.draw_links(painter, tf, &lines.links, &palette, Some(&mut texts));
            }
            self.draw_arcs_of_copies(painter, tf, &palette);
            self.draw_arcs(painter, tf, &paths, &lines.arcs, &palette);
            self.draw_frames(
                painter,
                tf,
                &boxes,
                &palette,
                true,
                &links.ports,
                Some(&mut texts),
            );
            self.draw_crossings(painter, tf, &lines, &palette);
            self.draw_ports(painter, tf, &links.ports, &palette, Some(&mut texts));
            self.draw_gaps(painter, tf, &palette, Some(&mut texts));
            self.draw_nodes(painter, tf, None, &palette);
            let labels = self.draw_labels(painter, tf, &paths, &palette, Some(&mut texts));
            self.draw_arc_colours(painter, tf, &paths, &labels, &palette);
        })
        .map(|picture| {
            // Labels of nodes outside the crop stay out.
            texts.retain(|t| crop.is_none_or(|c| c.contains(t.at)));
            picture.with_texts(texts, textbook)
        });
        self.textbook = false;
        self.show_links = show_links;
        self.selection = selection;
        (self.drag, self.arc_from, self.mode) = (drag, arc_from, mode);
        picture
    }
}
