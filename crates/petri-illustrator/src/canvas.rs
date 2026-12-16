//! The net canvas: drawing, pan and zoom, and the mouse and keyboard tools.

use eframe::egui::{
    self, Align2, Color32, FontId, Key, Modifiers, PointerButton, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Vec2,
};
use petri_core::{Arc, Direction, TransitionId};

use crate::app::{App, Mode, Tool};
use crate::diagram::{self, ArcPath, Connect, Node, Selection};
use crate::geometry::{self, PLACE_RADIUS, TRANSITION_SIZE};
use crate::labels;

/// Grid line spacing and snapping step, in diagram units.
const GRID: f32 = 20.0;
const SNAP: f32 = 10.0;
const MIN_ZOOM: f32 = 0.2;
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

/// A mouse drag in progress.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Drag {
    Pan,
    /// Moving a node; `grab` is the node's position minus the pointer's, in diagram units.
    Move {
        node: Node,
        grab: Vec2,
    },
    Arc {
        from: Node,
    },
}

/// Converts between diagram and screen coordinates for one frame.
#[derive(Debug, Clone, Copy)]
struct Transform {
    origin: Pos2,
    view: View,
}

impl Transform {
    fn to_screen(self, p: Pos2) -> Pos2 {
        self.origin + self.view.pan + p.to_vec2() * self.view.zoom
    }

    fn to_diagram(self, p: Pos2) -> Pos2 {
        ((p - self.origin - self.view.pan) / self.view.zoom).to_pos2()
    }

    fn scale(self, length: f32) -> f32 {
        length * self.view.zoom
    }
}

/// Colours of the canvas, taken from the current egui theme.
struct Palette {
    background: Color32,
    grid: Color32,
    ink: Color32,
    node_fill: Color32,
    accent: Color32,
    enabled: Color32,
    preferred: Color32,
    weak: Color32,
}

impl Palette {
    fn new(visuals: &egui::Visuals) -> Self {
        let dark = visuals.dark_mode;
        Self {
            background: visuals.extreme_bg_color,
            grid: if dark {
                Color32::from_white_alpha(10)
            } else {
                Color32::from_black_alpha(14)
            },
            ink: visuals.strong_text_color(),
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
        self.zoom_and_scroll(ui, &response);
        let tf = Transform {
            origin: rect.min,
            view: self.view,
        };
        let pointer = response.hover_pos().map(|p| tf.to_diagram(p));
        let tolerance = PICK_DISTANCE / self.view.zoom;

        self.keyboard(ui, rect);
        self.pointer(ui, &response, tf, tolerance);

        // Recompute after the edits above, so the frame shows the new state.
        let paths = diagram::arc_paths(&self.net);
        let hovered = pointer.and_then(|p| diagram::node_at(&self.net, p, tolerance));

        let painter = painter.with_clip_rect(rect);
        draw_grid(&painter, rect, tf, &palette);
        self.draw_arcs(&painter, tf, &paths, &palette);
        self.draw_arc_preview(&painter, tf, pointer, &palette);
        self.draw_nodes(&painter, tf, hovered, &palette);
        self.draw_labels(&painter, tf, &paths, &palette);
        if self.net.places.is_empty() && self.net.transitions.is_empty() {
            painter.text(
                rect.center(),
                Align2::CENTER_CENTER,
                "Empty net. Choose Place (P) or Transition (T) and click here.",
                FontId::proportional(15.0),
                palette.weak,
            );
        }
        if hovered.is_some() || self.drag.is_some() {
            ui.ctx().set_cursor_icon(match self.drag {
                Some(Drag::Pan) => egui::CursorIcon::Grabbing,
                Some(Drag::Move { .. }) => egui::CursorIcon::Grabbing,
                Some(Drag::Arc { .. }) => egui::CursorIcon::Crosshair,
                None if self.mode == Mode::Play => egui::CursorIcon::PointingHand,
                None => egui::CursorIcon::Grab,
            });
        }
    }

    fn zoom_and_scroll(&mut self, ui: &egui::Ui, response: &egui::Response) {
        let Some(hover) = response.hover_pos() else {
            return;
        };
        let (zoom, scroll) = ui.input(|i| (i.zoom_delta(), i.smooth_scroll_delta));
        if zoom != 1.0 {
            // Keep the point under the pointer in place.
            let origin = response.rect.min;
            let anchor = (hover - origin - self.view.pan) / self.view.zoom;
            self.view.zoom = (self.view.zoom * zoom).clamp(MIN_ZOOM, MAX_ZOOM);
            self.view.pan = hover - origin - anchor * self.view.zoom;
        } else {
            self.view.pan += scroll;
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
        let bounds = bounds.expand(PLACE_RADIUS + 40.0);
        let zoom = (rect.width() / bounds.width())
            .min(rect.height() / bounds.height())
            .clamp(MIN_ZOOM, 2.0);
        self.view.zoom = zoom;
        self.view.pan = rect.size() / 2.0 - bounds.center().to_vec2() * zoom;
    }

    fn keyboard(&mut self, ui: &egui::Ui, rect: Rect) {
        if ui.ctx().egui_wants_keyboard_input() {
            return;
        }
        let pressed = |key: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if pressed(Key::Escape) {
            self.arc_from = None;
            self.drag = None;
            self.selection = None;
        }
        if pressed(Key::F) {
            self.fit_to(rect);
        }
        if self.mode != Mode::Edit {
            return;
        }
        for tool in Tool::ALL {
            if pressed(tool.key()) {
                self.tool = tool;
                self.arc_from = None;
            }
        }
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            self.delete_selection();
        }
    }

    fn pointer(&mut self, ui: &egui::Ui, response: &egui::Response, tf: Transform, tolerance: f32) {
        let paths = diagram::arc_paths(&self.net);
        let hit = |app: &Self, screen: Pos2| -> Option<Selection> {
            let p = tf.to_diagram(screen);
            diagram::node_at(&app.net, p, tolerance)
                .map(Selection::Node)
                .or_else(|| diagram::arc_at(&paths, p, tolerance).map(Selection::Arc))
        };

        // Start of a drag.
        if response.drag_started_by(PointerButton::Middle)
            || response.drag_started_by(PointerButton::Secondary)
        {
            self.drag = Some(Drag::Pan);
        } else if response.drag_started_by(PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or_default();
            let at = hit(self, origin);
            self.drag = Some(match (self.mode, self.tool, at) {
                (Mode::Edit, Tool::Select, Some(Selection::Node(node))) => {
                    self.selection = Some(Selection::Node(node));
                    Drag::Move {
                        node,
                        grab: node.position(&self.net) - tf.to_diagram(origin),
                    }
                }
                (Mode::Edit, Tool::Arc, Some(Selection::Node(from))) => Drag::Arc { from },
                _ => Drag::Pan,
            });
        }

        // During a drag.
        if let Some(drag) = self.drag {
            match drag {
                Drag::Pan => self.view.pan += response.drag_delta(),
                Drag::Move { node, grab } => {
                    if let Some(p) = response.interact_pointer_pos() {
                        let free = ui.input(|i| i.modifiers.alt);
                        let target = tf.to_diagram(p) + grab;
                        let target = if free {
                            target
                        } else {
                            geometry::snap(target, SNAP)
                        };
                        if node.exists(&self.net) {
                            node.set_position(&mut self.net, target);
                        }
                    }
                }
                Drag::Arc { .. } => {}
            }
        }

        // End of a drag.
        if response.drag_stopped() {
            if let (Some(Drag::Arc { from }), Some(p)) =
                (self.drag, response.interact_pointer_pos())
                && let Some(Selection::Node(to)) = hit(self, p)
                && to != from
            {
                self.connect(from, to);
            }
            self.drag = None;
        }

        // Clicks.
        if response.clicked() {
            let Some(p) = response.interact_pointer_pos() else {
                return;
            };
            let at = hit(self, p);
            let spot = geometry::snap(tf.to_diagram(p), SNAP);
            match self.mode {
                Mode::Play => {
                    if let Some(Selection::Node(Node::Transition(t))) = at {
                        self.try_fire(t);
                    }
                }
                Mode::Edit => self.edit_click(at, spot),
            }
        }
    }

    fn edit_click(&mut self, at: Option<Selection>, spot: Pos2) {
        match (self.tool, at) {
            (Tool::Place, None) => {
                let node = diagram::add_place(&mut self.net, spot);
                self.selection = Some(Selection::Node(node));
            }
            (Tool::Transition, None) => {
                let node = diagram::add_transition(&mut self.net, spot);
                self.selection = Some(Selection::Node(node));
            }
            (Tool::Arc, Some(Selection::Node(node))) => match self.arc_from.take() {
                Some(from) if from != node => self.connect(from, node),
                Some(_) => {}
                None => {
                    self.arc_from = Some(node);
                    self.selection = Some(Selection::Node(node));
                }
            },
            (Tool::Arc, _) => {
                self.arc_from = None;
                self.selection = at;
            }
            _ => self.selection = at,
        }
    }

    fn connect(&mut self, from: Node, to: Node) {
        match diagram::connect(&mut self.net, from, to, self.arc_kind) {
            Connect::Added(i) => {
                self.selection = Some(Selection::Arc(i));
                self.status = None;
            }
            Connect::AddedStandardOutput(i) => {
                self.selection = Some(Selection::Arc(i));
                self.info("Output arcs are always standard, so a standard arc was drawn.");
            }
            Connect::Exists(i) => {
                self.selection = Some(Selection::Arc(i));
                self.info("This arc already exists; change its weight instead.");
            }
            Connect::SameKindOfNode => {
                self.error("An arc joins a place and a transition.");
            }
        }
    }

    fn try_fire(&mut self, t: TransitionId) {
        if self.enabled().contains(&t) {
            self.fire(t);
        } else {
            let name = self.net.transitions[t.0 as usize].name.clone();
            self.info(format!("{name} is not enabled."));
        }
    }

    // ---- drawing -------------------------------------------------------------------------

    fn draw_arcs(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        paths: &[ArcPath],
        palette: &Palette,
    ) {
        for (i, (arc, path)) in self.net.arcs.iter().zip(paths).enumerate() {
            let selected = self.selection == Some(Selection::Arc(i));
            let color = if selected {
                palette.accent
            } else {
                palette.ink
            };
            let width = if selected { 2.5 } else { 1.4 };
            draw_arc(painter, tf, arc, path, Stroke::new(width, color), palette);
        }
    }

    fn draw_arc_preview(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        pointer: Option<Pos2>,
        palette: &Palette,
    ) {
        let from = match self.drag {
            Some(Drag::Arc { from }) => Some(from),
            _ => self.arc_from,
        };
        let (Some(from), Some(pointer)) = (from, pointer) else {
            return;
        };
        if !from.exists(&self.net) {
            return;
        }
        let start = from.shape(&self.net).boundary_toward(pointer);
        let points = [tf.to_screen(start), tf.to_screen(pointer)];
        painter.extend(Shape::dashed_line(
            &points,
            Stroke::new(1.5, palette.accent),
            6.0,
            4.0,
        ));
    }

    fn draw_nodes(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        hovered: Option<Node>,
        palette: &Palette,
    ) {
        let enabled = if self.mode == Mode::Play {
            self.enabled()
        } else {
            Vec::new()
        };
        for node in diagram::nodes(&self.net) {
            let selected =
                self.selection == Some(Selection::Node(node)) || self.arc_from == Some(node);
            let width = match (selected, hovered == Some(node)) {
                (true, _) => 2.5,
                (false, true) => 2.2,
                _ => 1.5,
            };
            let outline = Stroke::new(
                width,
                if selected {
                    palette.accent
                } else {
                    palette.ink
                },
            );
            let center = tf.to_screen(node.position(&self.net));

            match node {
                Node::Place(id) => {
                    let radius = tf.scale(PLACE_RADIUS);
                    painter.circle(center, radius, palette.node_fill, outline);
                    let tokens = match self.mode {
                        Mode::Edit => self.net.places[id.0 as usize].initial_tokens,
                        Mode::Play => self.marking.get(id).unwrap_or(0),
                    };
                    draw_tokens(painter, tf, center, tokens, palette.ink);
                }
                Node::Transition(id) => {
                    let rect = Rect::from_center_size(center, TRANSITION_SIZE * tf.view.zoom);
                    let rank = enabled.iter().position(|&t| t == id);
                    let fill = match rank {
                        Some(0) => palette.preferred,
                        Some(_) => palette.enabled,
                        None => palette.ink,
                    };
                    painter.rect_filled(rect, tf.scale(1.5), fill);
                    if selected || hovered == Some(node) {
                        painter.rect_stroke(
                            rect.expand(tf.scale(2.0)),
                            tf.scale(2.5),
                            outline,
                            StrokeKind::Outside,
                        );
                    }
                }
            }
        }
    }

    /// Lines of a node's label: its name, and for a transition with a priority, the priority.
    fn label_lines(&self, node: Node) -> Vec<(String, bool)> {
        let mut lines = vec![(node.name(&self.net).to_owned(), false)];
        if let Node::Transition(id) = node {
            let priority = self.net.transitions[id.0 as usize].priority;
            if priority != 0 {
                lines.push((format!("p = {priority}"), true));
            }
        }
        lines
    }

    fn draw_labels(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        paths: &[ArcPath],
        palette: &Palette,
    ) {
        let font = FontId::proportional(tf.scale(13.0).clamp(7.0, 28.0));
        let galleys = |node: Node| -> Vec<std::sync::Arc<egui::Galley>> {
            self.label_lines(node)
                .into_iter()
                .map(|(text, weak)| {
                    let color = if weak { palette.weak } else { palette.ink };
                    painter.layout_no_wrap(text, font.clone(), color)
                })
                .collect()
        };
        let size_of = |node: Node| {
            let lines = galleys(node);
            let width = lines.iter().map(|g| g.size().x).fold(0.0, f32::max);
            let height: f32 = lines.iter().map(|g| g.size().y).sum();
            Vec2::new(width, height) / tf.view.zoom
        };
        for label in labels::place(&self.net, paths, size_of) {
            let rect =
                Rect::from_min_max(tf.to_screen(label.rect.min), tf.to_screen(label.rect.max));
            let mut y = rect.min.y;
            for galley in galleys(label.node) {
                let width = galley.size().x;
                let x = if label.direction.x < 0.0 {
                    rect.max.x - width
                } else if label.direction.x > 0.0 {
                    rect.min.x
                } else {
                    rect.center().x - width / 2.0
                };
                let height = galley.size().y;
                painter.galley(Pos2::new(x, y), galley, palette.ink);
                y += height;
            }
        }
    }
}

fn draw_grid(painter: &egui::Painter, rect: Rect, tf: Transform, palette: &Palette) {
    let step = tf.scale(GRID);
    if step < 8.0 {
        return;
    }
    let stroke = Stroke::new(1.0, palette.grid);
    let top_left = tf.to_diagram(rect.min);
    let mut x = (top_left.x / GRID).floor() * GRID;
    while tf.to_screen(Pos2::new(x, 0.0)).x <= rect.max.x {
        let sx = tf.to_screen(Pos2::new(x, 0.0)).x;
        painter.vline(sx, rect.y_range(), stroke);
        x += GRID;
    }
    let mut y = (top_left.y / GRID).floor() * GRID;
    while tf.to_screen(Pos2::new(0.0, y)).y <= rect.max.y {
        let sy = tf.to_screen(Pos2::new(0.0, y)).y;
        painter.hline(rect.x_range(), sy, stroke);
        y += GRID;
    }
}

/// Up to five tokens are drawn as dots, more as a number.
fn draw_tokens(painter: &egui::Painter, tf: Transform, center: Pos2, tokens: u64, color: Color32) {
    const DOTS: [&[(f32, f32)]; 5] = [
        &[(0.0, 0.0)],
        &[(-5.0, 0.0), (5.0, 0.0)],
        &[(0.0, -5.0), (-5.0, 4.0), (5.0, 4.0)],
        &[(-5.0, -5.0), (5.0, -5.0), (-5.0, 5.0), (5.0, 5.0)],
        &[
            (-6.0, -6.0),
            (6.0, -6.0),
            (0.0, 0.0),
            (-6.0, 6.0),
            (6.0, 6.0),
        ],
    ];
    match tokens {
        0 => {}
        1..=5 =>
        {
            #[allow(clippy::cast_possible_truncation)]
            for &(dx, dy) in DOTS[tokens as usize - 1] {
                painter.circle_filled(
                    center + Vec2::new(dx, dy) * tf.view.zoom,
                    tf.scale(3.2),
                    color,
                );
            }
        }
        _ => {
            painter.text(
                center,
                Align2::CENTER_CENTER,
                tokens.to_string(),
                FontId::proportional(tf.scale(13.0).clamp(7.0, 30.0)),
                color,
            );
        }
    }
}

/// Draws one arc with the end that shows its kind:
/// standard — filled arrowhead; inhibitor — small circle; dynamic priority — dashed line and an
/// open arrowhead; any other kind — arrowhead and the kind's name.
fn draw_arc(
    painter: &egui::Painter,
    tf: Transform,
    arc: &Arc,
    path: &ArcPath,
    stroke: Stroke,
    palette: &Palette,
) {
    let kind = match arc.direction {
        Direction::Input => arc.kind.as_str(),
        Direction::Output => "standard",
    };
    let points: Vec<Pos2> = path.points.iter().map(|&p| tf.to_screen(p)).collect();
    let Some(&tip) = points.last() else {
        return;
    };
    let dir = path.end_direction;
    let normal = dir.rot90();
    let head = tf.scale(10.0);
    let wing = tf.scale(4.5);

    match kind {
        "inhibitor" => {
            let radius = tf.scale(4.5);
            let center = tip - dir * radius;
            let mut line = points.clone();
            if let Some(last) = line.last_mut() {
                *last = center - dir * radius;
            }
            painter.line(line, stroke);
            painter.circle(center, radius, palette.background, stroke);
        }
        "dynamic-priority" => {
            painter.extend(Shape::dashed_line(
                &points,
                stroke,
                tf.scale(6.0),
                tf.scale(4.0),
            ));
            let base = tip - dir * head;
            painter.line_segment([base + normal * wing, tip], stroke);
            painter.line_segment([base - normal * wing, tip], stroke);
        }
        other => {
            let base = tip - dir * head;
            let mut line = points.clone();
            if let Some(last) = line.last_mut() {
                *last = base;
            }
            painter.line(line, stroke);
            painter.add(Shape::convex_polygon(
                vec![tip, base + normal * wing, base - normal * wing],
                stroke.color,
                Stroke::NONE,
            ));
            if other != "standard" {
                painter.text(
                    tf.to_screen(path.label) - normal * tf.scale(10.0),
                    Align2::CENTER_CENTER,
                    other,
                    FontId::proportional(tf.scale(11.0).clamp(7.0, 20.0)),
                    palette.weak,
                );
            }
        }
    }

    if arc.weight != 1 {
        painter.text(
            tf.to_screen(path.label) + normal * tf.scale(10.0),
            Align2::CENTER_CENTER,
            arc.weight.to_string(),
            FontId::proportional(tf.scale(12.0).clamp(7.0, 24.0)),
            stroke.color,
        );
    }
}
