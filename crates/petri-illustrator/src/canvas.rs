//! The net canvas: drawing, pan and zoom, and the mouse and keyboard tools.

use crate::i18n::{tr, trf};
use eframe::egui::{
    self, Align2, Color32, FontId, Key, Modifiers, PointerButton, Pos2, Rect, Sense, Shape, Stroke,
    StrokeKind, Vec2,
};
use petri_core::{Arc, CrossingStyle, Delay, Direction, PlaceId, TransitionId};

use crate::app::{App, Mode, Tool};
use crate::diagram::{self, ArcPath, Connect, Frame, Link, Node, Selection};
use crate::geometry::{self, PLACE_RADIUS};
use crate::labels;
use crate::links::{Crossing, Drawing, Handle, Hopped, Line, Port};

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

/// The lines of the net as they are drawn.
struct Lines {
    /// Those of the arcs, by arc index.
    arcs: Vec<Hopped>,
    /// Those of the links shown, by reference place.
    links: Vec<(PlaceId, Hopped)>,
    /// Where they cross, each with the arc or link whose colour a mark there has.
    crossings: Vec<(Crossing, Selection)>,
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
        self.draw_links(&painter, tf, &lines.links, &palette);
        self.draw_crossings(&painter, tf, &lines, &palette);
        let free = pointer.filter(|_| hovered.is_none());
        self.draw_crossing_rings(&painter, tf, &lines, free, &palette);
        self.draw_ports(&painter, tf, &links.ports, &palette, None);
        self.draw_link_ends(&painter, tf, &links, pointer, &palette);
        self.draw_box_corners(&painter, tf, &frames, &palette);
        self.draw_arc_preview(&painter, tf, &links, pointer, &palette);
        self.draw_nodes(&painter, tf, hovered, &palette);
        let labels = self.draw_labels(&painter, tf, &paths, &palette, None);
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
                tr("Empty net. Choose Place (P) or Transition (T) and click here."),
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
                Some(Drag::Move { .. } | Drag::Link | Drag::Bend { .. } | Drag::Resize { .. }) => {
                    egui::CursorIcon::Grabbing
                }
                Some(Drag::Arc { .. }) => egui::CursorIcon::Crosshair,
                Some(Drag::Select { .. }) => egui::CursorIcon::Crosshair,
                None if self.mode == Mode::Play => egui::CursorIcon::PointingHand,
                None => egui::CursorIcon::Grab,
            });
        }
        self.canvas_controls(ui, rect);
        self.arc_wheel(ui);
    }

    /// While `A` is held: after a moment the wheel of arc kinds round the pointer; on release, the
    /// kind under the pointer for the next arcs (none in the middle keeps the current one).
    fn arc_wheel(&mut self, ui: &egui::Ui) {
        let Some(wheel) = self.wheel else {
            return;
        };
        let typing = ui.ctx().egui_wants_keyboard_input();
        if self.mode != Mode::Edit || typing {
            self.wheel = None;
            return;
        }
        let (held, now, pointer) =
            ui.input(|i| (i.key_down(Key::A), i.time, i.pointer.hover_pos()));
        let kinds: Vec<&'static str> = self.registry.ids().collect();
        let hovered = pointer.and_then(|p| crate::arc_wheel::pick(wheel.center, p, kinds.len()));
        if held {
            if wheel.shown(now) {
                let painter = ui.ctx().layer_painter(egui::LayerId::new(
                    egui::Order::Foreground,
                    egui::Id::unique("arc-wheel"),
                ));
                crate::arc_wheel::draw(
                    &painter,
                    ui.visuals(),
                    wheel.center,
                    &kinds,
                    self.arc_kind,
                    hovered,
                );
                ui.ctx().request_repaint();
            } else {
                ui.ctx()
                    .request_repaint_after(std::time::Duration::from_secs_f64(wheel.left(now)));
            }
            return;
        }
        self.wheel = None;
        if wheel.shown(now)
            && let Some(kind) = hovered.and_then(|i| kinds.get(i))
        {
            self.arc_kind = kind;
            self.tool = Tool::Arc;
        }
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

    fn keyboard(&mut self, ui: &egui::Ui, rect: Rect, pointer: Option<Pos2>) {
        if ui.ctx().egui_wants_keyboard_input() || self.asks() {
            return;
        }
        let pressed = |key: Key| ui.input_mut(|i| i.consume_key(Modifiers::NONE, key));
        if pressed(Key::Escape) && !(self.drag.is_none() && self.leave_bend()) {
            self.arc_from = None;
            self.wheel = None;
            self.drag = None;
            self.selection.clear();
            self.crossing = None;
            self.repeats = None;
        }
        if pressed(Key::F) {
            self.fit_to(rect);
        }
        if pressed(Key::H) {
            self.view.pan = rect.size() / 2.0;
        }
        if self.mode != Mode::Edit {
            return;
        }
        for tool in Tool::ALL {
            if pressed(tool.key()) {
                self.tool = tool;
                self.arc_from = None;
                // Held, A brings up the wheel of arc kinds (its repeats keep the first press).
                if tool == Tool::Arc && self.wheel.is_none() {
                    let (at, now) = ui.input(|i| (i.pointer.hover_pos(), i.time));
                    self.wheel = Some(crate::arc_wheel::Wheel::new(at, rect, now));
                }
            }
        }
        if pressed(Key::Delete) || pressed(Key::Backspace) {
            self.delete_key();
        }
        if pressed(Key::R) {
            self.turn_or_reverse();
        }
        // Plus needs Shift on the main row: the key without it will do.
        if pressed(Key::Plus) || pressed(Key::Equals) {
            self.step_selection(true);
        }
        if pressed(Key::Minus) {
            self.step_selection(false);
        }
        let command = |key: Key| ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, key));
        if command(Key::A) {
            self.selection = diagram::select_all(&self.net);
        }
        if command(Key::D) {
            self.duplicate();
        }
        if command(Key::G) {
            self.make_object();
        }
        if command(Key::L) {
            self.arrange();
        }
        let events = ui.input(|i| i.events.clone());
        for event in events {
            match event {
                egui::Event::Copy => {
                    self.copy(ui.ctx());
                }
                egui::Event::Cut => {
                    if self.copy(ui.ctx()) {
                        self.delete_selection();
                    }
                }
                egui::Event::Paste(text) => self.paste(&text, pointer),
                _ => {}
            }
        }
    }

    /// The menu of a right click on the canvas: what can be done with the selection.
    fn context_menu(&mut self, response: &egui::Response) {
        if self.mode != Mode::Edit {
            return;
        }
        egui::Popup::context_menu(response).show(|ui| {
            if self.crossing_menu(ui) {
                return;
            }
            let any = !self.selection.is_empty();
            let item = |ui: &mut egui::Ui, enabled: bool, text: &str, keys: &str| {
                ui.add_enabled(enabled, egui::Button::new(text).shortcut_text(keys))
            };
            // Not where there are no objects: only a Petri net.
            if self.allows_objects()
                && item(ui, any, tr("Make Petri object"), "Ctrl+G")
                    .on_hover_text(tr(
                        "Put the selected nodes and objects into a new Petri object",
                    ))
                    .clicked()
            {
                self.make_object();
                ui.close();
            }
            if item(ui, any && self.tab.is_none(), tr("Find repeats"), "")
                .on_hover_text(crate::repeats_ui::find_hint())
                .clicked()
            {
                self.find_repeats();
                ui.close();
            }
            let arrange = if any {
                tr("Arrange selection")
            } else {
                tr("Arrange net")
            };
            if item(ui, true, arrange, "Ctrl+L").clicked() {
                self.arrange();
                ui.close();
            }
            ui.separator();
            if item(ui, any, tr("Copy"), "Ctrl+C").clicked() {
                self.copy(ui.ctx());
                ui.close();
            }
            if item(ui, any, tr("Duplicate"), "Ctrl+D").clicked() {
                self.duplicate();
                ui.close();
            }
            if item(ui, true, tr("Select all"), "Ctrl+A").clicked() {
                self.selection = diagram::select_all(&self.net);
                ui.close();
            }
            let arcs = self.selected_arcs();
            if !arcs.is_empty() {
                ui.separator();
                for (over, name) in [(true, tr("Bring to front")), (false, tr("Send to back"))] {
                    if item(ui, true, name, "").clicked() {
                        diagram::put_over(&mut self.net.arcs, &arcs, over);
                        ui.close();
                    }
                }
            }
            ui.separator();
            if item(ui, true, tr("Code"), "").clicked() {
                self.open_code();
                ui.close();
            }
            ui.separator();
            if item(ui, any, tr("Delete"), "Del").clicked() {
                self.delete_selection();
                ui.close();
            }
        });
    }

    /// Copies the selected nodes and the arcs between them to the clipboard, as native JSON.
    fn copy(&mut self, ctx: &egui::Context) -> bool {
        let fragment = diagram::extract(&self.net, &self.selection);
        if fragment.places.is_empty() && fragment.transitions.is_empty() {
            self.info(tr(
                "Select nodes to copy: arcs are copied together with both their ends.",
            ));
            return false;
        }
        match petri_io::to_json(&fragment) {
            Ok(text) => {
                ctx.copy_text(text);
                let nodes = fragment.places.len() + fragment.transitions.len();
                self.info(trf!(
                    "Copied {nodes} nodes and {a} arcs.",
                    nodes,
                    a = fragment.arcs.len()
                ));
                true
            }
            Err(e) => {
                self.error(trf!("Could not copy: {e}", e = crate::i18n::problem(&e)));
                false
            }
        }
    }

    /// Pastes a fragment from the clipboard, centred under the pointer if it is on the canvas.
    fn paste(&mut self, text: &str, pointer: Option<Pos2>) {
        let Ok(fragment) = petri_io::from_json(text) else {
            self.info(tr("The clipboard holds no part of a net."));
            return;
        };
        if let Err(e) = fragment.validate(&self.registry) {
            self.error(trf!("Cannot paste: {e}", e = crate::i18n::problem(&e)));
            return;
        }
        // Into a document that is only a Petri net, the net the fragment stands for.
        let nodes = fragment.places.len();
        let whole = |p: &petri_core::Place| p.reference.is_none_or(|r| (r.0 as usize) < nodes);
        let fragment = if self.allows_objects() {
            fragment
        } else if fragment.places.iter().all(whole) {
            crate::export::fused(&fragment)
        } else {
            self.error(crate::app::no_objects());
            return;
        };
        let offset = match (pointer, diagram::center(&fragment)) {
            (Some(pointer), Some(center)) => {
                geometry::snap(pointer, SNAP) - geometry::snap(center, SNAP)
            }
            _ => Vec2::splat(2.0 * GRID),
        };
        self.selection = diagram::merge(&mut self.net, &fragment, offset);
    }

    /// Copies the selected nodes next to themselves.
    fn duplicate(&mut self) {
        let fragment = diagram::extract(&self.net, &self.selection);
        if fragment.places.is_empty() && fragment.transitions.is_empty() {
            return;
        }
        self.selection = diagram::merge(&mut self.net, &fragment, Vec2::splat(2.0 * GRID));
    }

    fn pointer(&mut self, ui: &egui::Ui, response: &egui::Response, tf: Transform, tolerance: f32) {
        let paths = diagram::arc_paths(&self.net);
        let frames = diagram::frames(&self.net);
        let links = crate::links::drawing(&self.net, &frames);
        let hit = |app: &Self, screen: Pos2| -> Option<Selection> {
            let p = tf.to_diagram(screen);
            // Drawing arcs, a port is the place it stands for.
            let port = || {
                (app.mode == Mode::Edit && app.tool == Tool::Arc)
                    .then(|| links.port_at(p, tolerance))
                    .flatten()
                    .map(|place| Selection::Node(Node::Place(place)))
            };
            let link = || {
                (app.mode == Mode::Edit)
                    .then(|| links.line_at(p, tolerance, |l| app.link_shown(l, None)))
                    .flatten()
                    .map(Selection::Link)
            };
            diagram::node_at(&app.net, p, tolerance)
                .map(Selection::Node)
                .or_else(port)
                .or_else(|| {
                    diagram::arc_at(&app.net.arcs, &paths, p, tolerance).map(Selection::Arc)
                })
                .or_else(link)
                .or_else(|| diagram::object_at(&frames, p).map(Selection::Object))
        };

        let shift = ui.input(|i| i.modifiers.shift);

        // A right click on something not selected selects it, for the menu to act on.
        if response.secondary_clicked()
            && self.mode == Mode::Edit
            && let Some(at) = response.interact_pointer_pos()
            && !self.pick_crossing(tf.to_diagram(at), tolerance)
            && let Some(item) = hit(self, at)
            && !self.selection.contains(&item)
        {
            self.select(Some(item));
        }

        // Start of a drag.
        if response.drag_started_by(PointerButton::Middle)
            || response.drag_started_by(PointerButton::Secondary)
        {
            self.drag = Some(Drag::Pan);
        } else if response.drag_started_by(PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin()).unwrap_or_default();
            let at = hit(self, origin);
            let start = tf.to_diagram(origin);
            // Dragging an object's name moves the object; its first node leads the snapping.
            let grabbed = match at {
                Some(Selection::Node(node)) => Some(node),
                Some(Selection::Object(o)) => diagram::nodes_within(&self.net, o).first().copied(),
                _ => None,
            };
            self.link_drag = if self.mode == Mode::Edit && self.tool == Tool::Select && !shift {
                self.grab_link(&links, start, tolerance, at)
            } else {
                Vec::new()
            };
            let bend = if self.mode == Mode::Edit
                && self.tool == Tool::Select
                && !shift
                && self.link_drag.is_empty()
            {
                (self.grab_edge(&frames, start, tolerance, at))
                    .or_else(|| self.grab_arc(&paths, start, tolerance, at))
            } else {
                None
            };
            // The bend dragged is the one selected.
            self.bend = match (bend, self.link_drag.as_slice()) {
                (Some(Drag::Bend { arc, bend }), _) => Some((Selection::Arc(arc), bend)),
                (_, &[(r, Handle::Bend(i))]) => Some((Selection::Link(r), i)),
                _ => None,
            };
            self.drag = Some(match (self.mode, self.tool, at, grabbed) {
                _ if bend.is_some() => bend.unwrap_or(Drag::Pan),
                _ if !self.link_drag.is_empty() => Drag::Link,
                (Mode::Edit, Tool::Select, Some(item), Some(node)) => {
                    if !self.is_selected(item) {
                        if shift {
                            self.selection.push(item);
                        } else {
                            self.select(Some(item));
                        }
                    }
                    let net = &self.net;
                    // A node of an instance dragged alone changes its template (see
                    // `templates::adopt_moves`); its frame moves the whole instance.
                    let nodes = diagram::selected_nodes(net, &self.selection);
                    self.moving = nodes.into_iter().map(|n| (n, n.position(net))).collect();
                    Drag::Move {
                        grabbed: node,
                        origin: start,
                    }
                }
                (Mode::Edit, Tool::Select, ..) => Drag::Select {
                    origin: start,
                    adding: shift,
                },
                (Mode::Edit, Tool::Arc, Some(Selection::Node(from)), _) => Drag::Arc { from },
                _ => Drag::Pan,
            });
        }

        // During a drag.
        match self.drag {
            Some(Drag::Pan) => self.view.pan += response.drag_delta(),
            Some(Drag::Move { grabbed, origin }) => {
                if let Some(p) = response.interact_pointer_pos() {
                    self.move_selection(
                        grabbed,
                        tf.to_diagram(p) - origin,
                        ui.input(|i| i.modifiers.alt),
                    );
                }
            }
            Some(Drag::Bend { arc, bend }) => {
                if let Some(p) = response.interact_pointer_pos()
                    && arc < self.net.arcs.len()
                {
                    let p = tf.to_diagram(p);
                    let p = if ui.input(|i| i.modifiers.alt) {
                        p
                    } else {
                        geometry::snap(p, SNAP)
                    };
                    let mut points = diagram::bends(&self.net, &self.net.arcs[arc]);
                    if let Some(point) = points.get_mut(bend) {
                        *point = p;
                        diagram::set_bends(&mut self.net, arc, &points);
                    }
                }
            }
            Some(Drag::Resize { object, edges }) => {
                if let Some(p) = response.interact_pointer_pos()
                    && (object.0 as usize) < self.net.objects.len()
                {
                    crate::links::resize(&mut self.net, object, edges, tf.to_diagram(p));
                }
            }
            Some(Drag::Link) => {
                if let Some(p) = response.interact_pointer_pos() {
                    let p = tf.to_diagram(p);
                    let p = if ui.input(|i| i.modifiers.alt) {
                        p
                    } else {
                        geometry::snap(p, SNAP)
                    };
                    for &(reference, handle) in &self.link_drag {
                        crate::links::drag(&mut self.net, &frames, reference, handle, p);
                    }
                }
            }
            _ => {}
        }

        // End of a drag.
        if response.drag_stopped() {
            match (self.drag, response.interact_pointer_pos()) {
                (Some(Drag::Bend { arc, bend }), _) => {
                    let before = diagram::bends(&self.net, &self.net.arcs[arc]).len();
                    diagram::tidy_bend(&mut self.net, arc, bend);
                    if diagram::bends(&self.net, &self.net.arcs[arc]).len() < before {
                        self.bend = None;
                    }
                }
                (Some(Drag::Link), Some(p)) => self.drop_link(tf.to_diagram(p), tolerance),
                (Some(Drag::Arc { from }), Some(p)) => {
                    if let Some(Selection::Node(to)) = hit(self, p)
                        && to != from
                    {
                        self.connect(from, to);
                    }
                }
                (Some(Drag::Select { origin, adding }), Some(p)) => {
                    let area = Rect::from_two_pos(origin, tf.to_diagram(p));
                    let items = diagram::select_in_rect(&self.net, area);
                    if !adding {
                        self.selection.clear();
                    }
                    self.add_to_selection(items);
                }
                _ => {}
            }
            self.drag = None;
            self.moving.clear();
            self.link_drag.clear();
        }

        // A double click on a bend of the selected arc takes it out.
        if response.double_clicked()
            && self.mode == Mode::Edit
            && let Some(p) = response.interact_pointer_pos()
            && let Some(Selection::Arc(arc)) = self.single()
            && let Some(bend) = self.bend_at(arc, tf.to_diagram(p), tolerance)
        {
            diagram::remove_bend(&mut self.net, arc, bend);
            self.bend = None;
            return;
        }

        // A double click on a bend of a selected link takes it out.
        if response.double_clicked()
            && self.mode == Mode::Edit
            && let Some(p) = response.interact_pointer_pos()
            && let Some(Selection::Link(r)) = self.single()
            && let Some(Handle::Bend(i)) = links.handle_at(r, tf.to_diagram(p), tolerance)
        {
            crate::links::remove_bend(&mut self.net, r, i);
            self.bend = None;
            return;
        }

        // A double click on an object's name folds or unfolds it.
        if response.double_clicked()
            && let Some(p) = response.interact_pointer_pos()
            && let Some(Selection::Object(o)) = hit(self, p)
        {
            let object = &mut self.net.objects[o.0 as usize];
            object.collapsed = !object.collapsed;
            return;
        }

        // Clicks.
        if response.clicked() {
            let Some(p) = response.interact_pointer_pos() else {
                return;
            };
            // A bend of the line selected lies over everything, as it is drawn.
            let bend = (self.mode == Mode::Edit && self.tool == Tool::Select && !shift)
                .then(|| self.selected_bend_at(&links, tf.to_diagram(p), tolerance))
                .flatten();
            self.bend = bend;
            self.crossing = None;
            if bend.is_some() {
                return;
            }
            if self.mode == Mode::Edit
                && self.tool == Tool::Select
                && !shift
                && self.pick_crossing(tf.to_diagram(p), tolerance)
            {
                return;
            }
            let at = hit(self, p);
            let spot = geometry::snap(tf.to_diagram(p), SNAP);
            match self.mode {
                Mode::Play => {
                    if let Some(Selection::Node(Node::Transition(t))) = at {
                        self.try_fire(t);
                    }
                }
                Mode::Edit => {
                    self.edit_click(at, spot, shift);
                    // Clicked at a bend, a line is selected with it.
                    if self.tool == Tool::Select && !shift {
                        self.bend = self.selected_bend_at(&links, tf.to_diagram(p), tolerance);
                    }
                }
                Mode::Simulate => {}
            }
        }
    }

    /// Moves the dragged nodes by `delta` from where they started. The grabbed node snaps to the
    /// grid (unless `free`), and the others keep their places relative to it.
    fn move_selection(&mut self, grabbed: Node, delta: Vec2, free: bool) {
        let Some(&(_, start)) = self.moving.iter().find(|(n, _)| *n == grabbed) else {
            return;
        };
        let delta = if free {
            delta
        } else {
            geometry::snap(start + delta, SNAP) - start
        };
        // The bends of the links between the nodes moved go along.
        let nodes: Vec<Node> = self.moving.iter().map(|&(n, _)| n).collect();
        let step = start + delta - grabbed.position(&self.net);
        crate::links::move_bends(&mut self.net, &nodes, step);
        diagram::hold_bends(&mut self.net, &nodes, step);
        for &(node, from) in &self.moving {
            if node.exists(&self.net) {
                node.set_position(&mut self.net, from + delta);
            }
        }
    }

    /// Unselects the bend selected, its line staying selected. Returns whether there was one.
    fn leave_bend(&mut self) -> bool {
        let selected = self.selected_bend().is_some();
        self.bend = None;
        selected
    }

    /// The bend of the line selected within `tolerance` of `p`.
    fn selected_bend_at(
        &self,
        links: &Drawing,
        p: Pos2,
        tolerance: f32,
    ) -> Option<(Selection, usize)> {
        let item = self.single()?;
        let bend = match item {
            Selection::Arc(arc) => self.bend_at(arc, p, tolerance)?,
            Selection::Link(r) => match links.handle_at(r, p, tolerance)? {
                Handle::Bend(i) => i,
                Handle::From | Handle::To => return None,
            },
            Selection::Node(_) | Selection::Object(_) => return None,
        };
        Some((item, bend))
    }

    /// The bend of arc `arc` within `tolerance` of `p`.
    fn bend_at(&self, arc: usize, p: Pos2, tolerance: f32) -> Option<usize> {
        diagram::bends(&self.net, self.net.arcs.get(arc)?)
            .iter()
            .position(|b| b.distance(p) <= tolerance)
    }

    /// The drag that starts at `p` on an arc: of a bend of the selected one, or of a new bend of
    /// the arc under it, which gets selected.
    fn grab_arc(
        &mut self,
        paths: &[ArcPath],
        p: Pos2,
        tolerance: f32,
        at: Option<Selection>,
    ) -> Option<Drag> {
        if let Some(Selection::Arc(arc)) = self.single()
            && let Some(bend) = self.bend_at(arc, p, tolerance)
        {
            return Some(Drag::Bend { arc, bend });
        }
        let Some(Selection::Arc(arc)) = at else {
            return None;
        };
        let bend = match self.bend_at(arc, p, tolerance) {
            Some(bend) => bend,
            None => {
                diagram::add_bend(&mut self.net, paths.get(arc)?, arc, geometry::snap(p, SNAP))?
            }
        };
        self.select(Some(Selection::Arc(arc)));
        Some(Drag::Bend { arc, bend })
    }

    /// The drag that starts at `p` on an edge or a corner of the selected folded object's box.
    fn grab_edge(
        &self,
        frames: &[Frame],
        p: Pos2,
        tolerance: f32,
        at: Option<Selection>,
    ) -> Option<Drag> {
        let Some(Selection::Object(object)) = self.single() else {
            return None;
        };
        // Not through what lies over the edge.
        if at.is_some_and(|item| item != Selection::Object(object)) {
            return None;
        }
        let frame = (frames.iter()).find(|f| f.object == object && f.collapsed)?;
        let edges = crate::links::edges_at(frame.rect, p, tolerance)?;
        Some(Drag::Resize { object, edges })
    }

    /// The parts of links' lines a drag from `p` moves: an end or a bend of the selected link, the
    /// ends at the port under `p`, or a new bend of the line under it, which gets selected.
    fn grab_link(
        &mut self,
        links: &Drawing,
        p: Pos2,
        tolerance: f32,
        at: Option<Selection>,
    ) -> Vec<(PlaceId, Handle)> {
        if let Some(Selection::Link(r)) = self.single()
            && let Some(handle) = links.handle_at(r, p, tolerance)
        {
            return vec![(r, handle)];
        }
        if matches!(at, Some(Selection::Node(_))) {
            return Vec::new();
        }
        let ends = links.ends_at_port(p, tolerance);
        if !ends.is_empty() {
            if let [(r, _)] = ends[..] {
                self.select(Some(Selection::Link(r)));
            }
            return ends;
        }
        if let Some(Selection::Link(r)) = at
            && let Some(handle) = links.bend(&mut self.net, r, geometry::snap(p, SNAP))
        {
            self.select(Some(Selection::Link(r)));
            return vec![(r, handle)];
        }
        Vec::new()
    }

    /// The end of a drag of links' lines at `p`: a bend that hardly bends goes, and an end let go
    /// over another place standing for the same one goes to that place.
    fn drop_link(&mut self, p: Pos2, tolerance: f32) {
        let [(reference, handle)] = self.link_drag[..] else {
            return;
        };
        let frames = diagram::frames(&self.net);
        if let Handle::Bend(i) = handle {
            let bends = |app: &Self| {
                let line = &app.net.places[reference.0 as usize].line;
                line.route(app.net.view).bends.len()
            };
            let before = bends(self);
            crate::links::tidy_bend(&mut self.net, &frames, reference, i);
            if bends(self) < before {
                self.bend = None;
            }
            return;
        }
        let over = match diagram::node_at(&self.net, p, tolerance) {
            Some(Node::Place(q)) => Some(q),
            Some(Node::Transition(_)) => None,
            None => crate::links::drawing(&self.net, &frames).port_at(p, tolerance),
        };
        let Some(q) = over.filter(|&q| {
            q != reference
                && Some(q) != self.net.link_end(reference)
                && self.net.resolve(q) == self.net.resolve(reference)
        }) else {
            return;
        };
        if handle == Handle::From {
            self.info(tr(
                "This end is the reference place itself: drag the other end of the line.",
            ));
            return;
        }
        if let Some(changed) = self.net.draw_link(reference, q) {
            self.select(Some(Selection::Link(changed)));
            let name = self.net.qualified_place_name(q);
            self.info(trf!("The line now goes to {name}.", name));
        }
    }

    fn edit_click(&mut self, at: Option<Selection>, spot: Pos2, shift: bool) {
        match (self.tool, at) {
            (Tool::Place | Tool::Transition, None) => {
                // Drawn inside an open object's frame, the node joins the object.
                let inside = diagram::frames(&self.net)
                    .into_iter()
                    .rev()
                    .find(|f| !f.collapsed && f.rect.contains(spot))
                    .map(|f| f.object);
                let node = if self.tool == Tool::Place {
                    diagram::add_place(&mut self.net, spot)
                } else {
                    diagram::add_transition(&mut self.net, spot)
                };
                node.set_object(&mut self.net, inside);
                self.select(Some(Selection::Node(node)));
            }
            (Tool::Arc, Some(Selection::Node(node))) => match self.arc_from.take() {
                Some(from) if from != node => self.connect(from, node),
                Some(_) => {}
                None => {
                    self.arc_from = Some(node);
                    self.select(Some(Selection::Node(node)));
                }
            },
            (Tool::Arc, _) => {
                self.arc_from = None;
                self.select(at);
            }
            (_, Some(item)) if shift => self.toggle(item),
            (_, None) if shift => {}
            _ => self.select(at),
        }
    }

    fn connect(&mut self, from: Node, to: Node) {
        if let (Node::Place(a), Node::Place(b)) = (from, to) {
            self.link(a, b);
            return;
        }
        // A port of a folded object links to places only: its arcs are inside.
        if !from.visible(&self.net) || !to.visible(&self.net) {
            self.error(tr(
                "A folded object's port links to places. Unfold the object to draw arcs.",
            ));
            return;
        }
        match diagram::connect(&mut self.net, from, to, self.arc_kind) {
            Connect::Added(i) => {
                self.select(Some(Selection::Arc(i)));
                self.status = None;
            }
            Connect::AddedStandardOutput(i) => {
                self.select(Some(Selection::Arc(i)));
                self.info(tr(
                    "Output arcs are always standard, so a standard arc was drawn.",
                ));
            }
            Connect::WeightAdded(i) => {
                self.select(Some(Selection::Arc(i)));
                let weight = self.net.arcs[i].weight;
                self.info(trf!(
                    "The arc was there already: its weight is now {weight}.",
                    weight
                ));
            }
            Connect::SameKindOfNode => {
                self.error(tr("An arc joins a place and a transition."));
            }
        }
    }

    /// A line from a place to a place: links a reference place to the other one.
    fn link(&mut self, a: PlaceId, b: PlaceId) {
        // One place already: only its line may change.
        let same = self.net.resolve(a) == self.net.resolve(b);
        // An input of an instance that is not connected yet is a place of its own.
        for (input, other) in [(a, b), (b, a)] {
            if !same
                && self.unconnected_input(input)
                && Node::Place(other).object(&self.net) != Node::Place(input).object(&self.net)
            {
                let place = self.net.resolve(other);
                diagram::connect_reference(&mut self.net, input, other);
                self.expected = true;
                self.select(Some(Selection::Node(Node::Place(input))));
                let name = self.net.qualified_place_name(place);
                self.info(trf!("The input is connected to {name}.", name));
                return;
            }
        }
        // A place of an instance that is not an input yet: it becomes one (in the other
        // instances it stays a place of their own). The place the line starts from first.
        if self.tab.is_none() && !same {
            for (input, other) in [(a, b), (b, a)] {
                if let Some(text) = self.make_input(input, other) {
                    self.select(Some(Selection::Node(Node::Place(input))));
                    self.info(text);
                    return;
                }
            }
        }
        match diagram::link(&mut self.net, a, b) {
            Link::Linked { reference, place } => {
                self.select(Some(Selection::Node(Node::Place(reference))));
                let name = self.net.qualified_place_name(place);
                self.info(trf!("The reference place now stands for {name}.", name));
            }
            Link::Joined { reference, place } => {
                self.select(Some(Selection::Node(Node::Place(reference))));
                let name = self.net.qualified_place_name(place);
                self.info(trf!("Linked: this place now stands for {name}, one place with one marking; each keeps its name.", name));
            }
            Link::Redrawn { reference, place } => {
                self.select(Some(Selection::Link(reference)));
                let from = self.net.qualified_place_name(reference);
                let name = self.net.qualified_place_name(place);
                self.info(trf!("The line of {from} now goes to {name}.", from, name));
            }
            Link::Already => self.info(tr("These places are linked already.")),
            Link::BothReal => self.error(tr(
                "An arc joins a place and a transition. Places link only between different \
                 objects: draw the line from a place of one object to a place of another.",
            )),
            Link::BothMarked => self.error(tr(
                "Both places have tokens: a linked place has one marking. Leave tokens in only \
                 one of them, then draw the line again.",
            )),
        }
    }

    /// Makes place `p` of an instance an input of its template, connected to `other`, if `p`
    /// is a place of its own and `other` is outside its object. Returns what to say.
    fn make_input(&mut self, p: PlaceId, other: PlaceId) -> Option<String> {
        let place = &self.net.places[p.0 as usize];
        let o = place.object?;
        let role = place.role?;
        if place.reference.is_some() || Node::Place(other).object(&self.net) == Some(o) {
            return None;
        }
        let name = self.net.objects[o.0 as usize].template.clone()?;
        let template = self.net.templates.iter_mut().find(|t| t.name == name)?;
        if !template.inputs.contains(&role) {
            template.inputs.push(role);
            template.inputs.sort_unstable();
        }
        let target = self.net.resolve(other);
        diagram::connect_reference(&mut self.net, p, other);
        self.expected = true;
        let place_name = self.net.places[p.0 as usize].name.clone();
        let object = self.net.objects[o.0 as usize].name.clone();
        Some(trf!(
            "{place_name} is now an input of template {name}: in {object} it stands for {a}. Other instances keep it as a place of their own until connected.",
            place_name,
            name,
            object,
            a = self.net.qualified_place_name(target)
        ))
    }

    /// Whether `p` is an input of a template instance that is not connected.
    fn unconnected_input(&self, p: PlaceId) -> bool {
        let place = &self.net.places[p.0 as usize];
        place.reference.is_none()
            && place.object.is_some_and(|o| {
                crate::templates::template_of(&self.net, o)
                    .is_some_and(|t| place.role.is_some_and(|r| t.inputs.contains(&r)))
            })
    }

    fn try_fire(&mut self, t: TransitionId) {
        if self.enabled().contains(&t) {
            self.fire(t);
        } else {
            let name = self.net.transitions[t.0 as usize].name.clone();
            self.info(trf!("{name} is not enabled.", name));
        }
    }

    // ---- drawing -------------------------------------------------------------------------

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
                self.draw_links(painter, tf, &lines.links, &palette);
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
            self.draw_nodes(painter, tf, None, &palette);
            self.draw_labels(painter, tf, &paths, &palette, Some(&mut texts));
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

    /// Whether the line of a link is drawn: always between boxes in the folded view, else with
    /// "Show links", or if it or one of the things it joins is selected or hovered.
    pub(crate) fn link_shown(&self, line: &Line, hovered: Option<Node>) -> bool {
        if self.show_links
            || self.net.view == petri_core::View::Folded
            || self.is_selected(Selection::Link(line.reference))
            || (self.selected_crossing())
                .is_some_and(|(ids, _)| ids.contains(&petri_core::LineId::Link(line.reference)))
        {
            return true;
        }
        [line.reference, line.to].into_iter().any(|p| {
            let node = Node::Place(p);
            hovered == Some(node)
                || self.is_selected(Selection::Node(node))
                || (node.object(&self.net)).is_some_and(|o| self.is_selected(Selection::Object(o)))
        })
    }

    /// The lines of the arcs and of the links shown, with their crossings.
    fn lines(&self, paths: &[ArcPath], links: &Drawing, hovered: Option<Node>) -> Lines {
        let shown: Vec<&Line> = (links.lines.iter())
            .filter(|l| self.link_shown(l, hovered))
            .collect();
        let tracks = crate::links::tracks(&self.net, paths, &shown);
        let crossings = crate::links::styled_crossings(&self.net, &tracks, self.usual_crossings());
        let mut arcs = crate::links::hopping(&tracks, &crossings);
        let lines = arcs.split_off(paths.len());
        let marks = (crossings.into_iter())
            .map(|c| {
                let line = c.marked(&tracks);
                let line = (line.checked_sub(paths.len())).map_or(Selection::Arc(line), |i| {
                    Selection::Link(shown[i].reference)
                });
                (c, line)
            })
            .collect();
        Lines {
            arcs,
            links: shown.iter().map(|l| l.reference).zip(lines).collect(),
            crossings: marks,
        }
    }

    /// The marks where lines cross, over the lines.
    fn draw_crossings(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        lines: &Lines,
        palette: &Palette,
    ) {
        for (crossing, line) in &lines.crossings {
            let color = match *line {
                Selection::Arc(i) => self.arc_stroke(i, palette).color,
                Selection::Link(r) => self.link_stroke(r, palette).color,
                Selection::Node(_) | Selection::Object(_) => continue,
            };
            let at = tf.to_screen(crossing.at);
            let radius = tf.scale(crossing.size / 2.0);
            match crossing.style {
                CrossingStyle::Hops | CrossingStyle::Plain => {}
                CrossingStyle::Dots => {
                    painter.circle_filled(at, radius, color);
                }
                // Not filled: the lines show in it.
                CrossingStyle::Circles => {
                    painter.circle_stroke(at, radius, Stroke::new(1.4, color));
                }
                // Halfway between the lines, not to be taken for one of them.
                CrossingStyle::Crosses => {
                    let arm = crossing.axis * (1.5 * radius);
                    for arm in [arm, arm.rot90()] {
                        painter.line_segment([at - arm, at + arm], Stroke::new(1.8, color));
                    }
                }
            }
        }
    }

    /// Rings round the crossing selected and the one under the pointer, which a click selects.
    fn draw_crossing_rings(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        lines: &Lines,
        pointer: Option<Pos2>,
        palette: &Palette,
    ) {
        let all = || lines.crossings.iter().map(|(c, _)| c);
        let ring = |c: &Crossing, stroke: Stroke| {
            painter.circle_stroke(tf.to_screen(c.at), tf.scale(c.size / 2.0) + 5.0, stroke);
        };
        let selected = self.selected_crossing();
        if let Some(c) = all().find(|c| selected == Some((c.ids, c.nth))) {
            ring(c, Stroke::new(2.0, palette.accent));
        }
        let picks = self.mode == Mode::Edit && self.tool == Tool::Select && self.drag.is_none();
        if let Some(p) = pointer.filter(|_| picks)
            && let Some(c) =
                crate::crossings_ui::crossing_at(all(), p, PICK_DISTANCE / self.view.zoom)
        {
            ring(c, Stroke::new(1.0, palette.accent));
        }
    }

    fn arc_stroke(&self, i: usize, palette: &Palette) -> Stroke {
        let selected = self.is_selected(Selection::Arc(i));
        let color = match self.net.arcs[i].color {
            None if selected => palette.accent,
            None => palette.ink,
            Some(color) => crate::colors_ui::shown(color),
        };
        Stroke::new(if selected { 2.5 } else { 1.4 }, color)
    }

    fn link_stroke(&self, reference: PlaceId, palette: &Palette) -> Stroke {
        let own = self.net.places[reference.0 as usize].line.color;
        let own = own.map(crate::colors_ui::shown);
        if self.is_selected(Selection::Link(reference)) {
            Stroke::new(2.5, own.unwrap_or(palette.accent))
        } else {
            // Paler than what is selected, but opaque: the marks of crossings lie on the lines.
            let usual = palette.background.lerp_to_gamma(palette.accent, 0.8);
            Stroke::new(1.5, own.unwrap_or(usual))
        }
    }

    fn draw_links(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        lines: &[(PlaceId, Hopped)],
        palette: &Palette,
    ) {
        for (reference, line) in lines {
            let stroke = self.link_stroke(*reference, palette);
            let points: Vec<Pos2> = line.points.iter().map(|&p| tf.to_screen(p)).collect();
            // As a selected arc: on a wide band, its own colour kept.
            if self.is_selected(Selection::Link(*reference))
                && self.net.places[reference.0 as usize].line.color.is_some()
            {
                let band = Stroke::new(9.0, palette.accent.gamma_multiply(0.3));
                painter.line(points.clone(), band);
            }
            draw_hops(painter, line, &points, stroke);
            painter.extend(Shape::dashed_line(
                &points,
                stroke,
                tf.scale(3.0),
                tf.scale(4.0),
            ));
        }
    }

    /// The corners of the selected folded object's box, to stretch it by.
    fn draw_box_corners(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        frames: &[Frame],
        palette: &Palette,
    ) {
        let Some(Selection::Object(object)) = self.single() else {
            return;
        };
        if self.mode != Mode::Edit {
            return;
        }
        let Some(frame) = (frames.iter()).find(|f| f.object == object && f.collapsed) else {
            return;
        };
        let r = frame.rect;
        for p in [
            r.left_top(),
            r.right_top(),
            r.left_bottom(),
            r.right_bottom(),
        ] {
            painter.rect(
                Rect::from_center_size(tf.to_screen(p), Vec2::splat(7.0)),
                1.0,
                palette.background,
                Stroke::new(1.5, palette.accent),
                StrokeKind::Middle,
            );
        }
    }

    /// On the selected arc its bends; on the selected link, what can be dragged; while its end is, the places it can go to.
    fn draw_link_ends(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        links: &Drawing,
        pointer: Option<Pos2>,
        palette: &Palette,
    ) {
        let selected = self.selected_bend().map(|(_, i)| i);
        // `first` of the points is the first bend; the one selected is larger and filled.
        let handles = |points: &[Pos2], first: usize| {
            for (i, &p) in points.iter().enumerate() {
                let chosen = selected.is_some_and(|s| s + first == i);
                let (side, fill) = if chosen {
                    (11.0, palette.accent)
                } else {
                    (7.0, palette.background)
                };
                painter.rect(
                    Rect::from_center_size(tf.to_screen(p), Vec2::splat(side)),
                    1.0,
                    fill,
                    Stroke::new(1.5, palette.accent),
                    StrokeKind::Middle,
                );
            }
        };
        let reference = match self.single() {
            Some(Selection::Link(reference)) => reference,
            Some(Selection::Arc(arc)) if arc < self.net.arcs.len() => {
                handles(&diagram::bends(&self.net, &self.net.arcs[arc]), 0);
                return;
            }
            _ => return,
        };
        let Some(line) = links.line(reference) else {
            return;
        };
        // Before the bends is the end at the reference place.
        handles(&line.points, 1);
        let dragging = matches!(self.drag, Some(Drag::Link))
            && self.link_drag.as_slice() == [(reference, Handle::To)];
        if !dragging {
            return;
        }
        if let Some(pointer) = pointer {
            painter.line_segment(
                [tf.to_screen(line.points[0]), tf.to_screen(pointer)],
                Stroke::new(1.0, palette.accent.gamma_multiply(0.5)),
            );
        }
        let ring = Stroke::new(2.0, palette.accent);
        let target = self.net.resolve(reference);
        for i in 0..self.net.places.len() {
            let p = diagram::place_id(i);
            let node = Node::Place(p);
            if p != reference && self.net.resolve(p) == target && node.visible(&self.net) {
                let at = tf.to_screen(node.position(&self.net));
                painter.circle_stroke(at, tf.scale(PLACE_RADIUS + 5.0), ring);
            }
        }
        for port in &links.ports {
            if port.place != reference && self.net.resolve(port.place) == target {
                let at = tf.to_screen(port.at);
                painter.circle_stroke(at, tf.scale(diagram::PORT_RADIUS + 4.0), ring);
            }
        }
    }

    /// Frames of open objects (`collapsed` false, under the arcs), or the boxes of collapsed
    /// ones (`collapsed` true, over the arcs that reach them).
    #[allow(clippy::too_many_arguments)]
    fn draw_frames(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        frames: &[Frame],
        palette: &Palette,
        collapsed: bool,
        ports: &[Port],
        mut texts: Option<&mut Vec<crate::export::Text>>,
    ) {
        use crate::export::{Anchor, Text};
        let font = FontId::proportional(tf.scale(13.0).clamp(7.0, 28.0));
        let small = FontId::proportional(tf.scale(10.5).clamp(6.0, 23.0));
        for frame in frames.iter().filter(|f| f.collapsed == collapsed) {
            let object = &self.net.objects[frame.object.0 as usize];
            let name = object.label();
            let selected = self.is_selected(Selection::Object(frame.object));
            let color = if selected {
                palette.accent
            } else {
                palette.weak
            };
            let stroke = Stroke::new(if selected { 2.0 } else { 1.2 }, color);
            let rect =
                Rect::from_min_max(tf.to_screen(frame.rect.min), tf.to_screen(frame.rect.max));
            let title =
                Rect::from_min_max(tf.to_screen(frame.title.min), tf.to_screen(frame.title.max));
            let radius = tf.scale(6.0);
            let mut priority = if object.priority != 0
                || self.show_zero_parameters
                || diagram::object_priority_decides(&self.net, frame.object)
            {
                format!("p = {}", object.priority)
            } else {
                String::new()
            };
            if let Some(template) = &object.template {
                let sep = if priority.is_empty() { "" } else { ", " };
                priority = format!("{template}{sep}{priority}");
            }
            if self.mode == Mode::Simulate && object.count > 1 {
                let copy = trf!("copy {n}", n = self.sim.copy(&self.net, frame.object));
                let sep = if priority.is_empty() { "" } else { ", " };
                priority = format!("{priority}{sep}{copy}");
            }
            if frame.collapsed {
                painter.rect(
                    rect,
                    radius,
                    palette.node_fill,
                    Stroke::new(
                        stroke.width + 0.5,
                        if selected {
                            palette.accent
                        } else {
                            palette.ink
                        },
                    ),
                    StrokeKind::Inside,
                );
                let middle = tf.to_screen(crate::links::name_center(
                    &self.net,
                    frame.object,
                    frame.rect,
                    ports,
                ));
                let up = if priority.is_empty() {
                    0.0
                } else {
                    tf.scale(7.0)
                };
                if let Some(texts) = texts.as_deref_mut() {
                    // For a picture: SVG text, centred whatever font draws it.
                    let at = middle + Vec2::new(0.0, 4.5 - up);
                    texts.push(Text::new(at, name.clone(), 13.0, Anchor::Middle));
                    if !priority.is_empty() {
                        let mut kind = Text::new(
                            middle + Vec2::new(0.0, 14.0),
                            priority,
                            10.5,
                            Anchor::Middle,
                        );
                        kind.color = palette.weak;
                        texts.push(kind);
                    }
                    continue;
                }
                painter.text(
                    middle - Vec2::new(0.0, up),
                    Align2::CENTER_CENTER,
                    &name,
                    font.clone(),
                    palette.ink,
                );
                if !priority.is_empty() {
                    painter.text(
                        middle + Vec2::new(0.0, tf.scale(10.0)),
                        Align2::CENTER_CENTER,
                        priority,
                        small.clone(),
                        palette.weak,
                    );
                }
            } else {
                // White in a figure, tinted on the canvas.
                let fill = if self.textbook {
                    Color32::WHITE
                } else {
                    palette.accent.gamma_multiply(0.04)
                };
                painter.rect(rect, radius, fill, stroke, StrokeKind::Inside);
                let pad = tf.scale(6.0);
                if let Some(texts) = texts.as_deref_mut() {
                    // For a picture: the name and the template in one line of SVG text, so
                    // that a wider font does not run them together.
                    let at = Pos2::new(title.min.x + pad, title.center().y + 4.5);
                    let mut heading = Text::new(at, name.clone(), 13.0, Anchor::Start);
                    heading.color = if selected {
                        palette.accent
                    } else {
                        palette.ink
                    };
                    if !priority.is_empty() {
                        heading.suffix = Some((priority, 10.5, palette.weak));
                    }
                    texts.push(heading);
                    continue;
                }
                let left = painter.text(
                    Pos2::new(title.min.x + pad, title.center().y),
                    Align2::LEFT_CENTER,
                    &name,
                    font.clone(),
                    if selected {
                        palette.accent
                    } else {
                        palette.ink
                    },
                );
                if !priority.is_empty() {
                    painter.text(
                        Pos2::new(left.max.x + pad, title.center().y),
                        Align2::LEFT_CENTER,
                        priority,
                        small.clone(),
                        palette.weak,
                    );
                }
            }
        }
    }

    fn draw_ports(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        ports: &[Port],
        palette: &Palette,
        mut texts: Option<&mut Vec<crate::export::Text>>,
    ) {
        use crate::export::{Anchor, Text};
        let small = FontId::proportional(tf.scale(10.5).clamp(6.0, 23.0));
        for port in ports {
            let at = tf.to_screen(port.at);
            let r = tf.scale(diagram::PORT_RADIUS);
            let fill = if self.textbook {
                Color32::from_gray(0xc8)
            } else {
                palette.node_fill
            };
            painter.circle(at, r, fill, Stroke::new(1.3, palette.ink));
            // Coloured as the links, apart from the object's name; grey in a figure.
            let ink = if self.textbook {
                Color32::from_gray(0x60)
            } else {
                palette.accent
            };
            // Inside the box, clear of the lines outside.
            let gap = r + tf.scale(crate::links::LABEL_GAP);
            let row = tf.scale(3.0);
            let (offset, align) = if port.outward.x < 0.0 {
                (Vec2::new(gap, 0.0), Align2::LEFT_CENTER)
            } else if port.outward.x > 0.0 {
                (Vec2::new(-gap, 0.0), Align2::RIGHT_CENTER)
            } else if port.outward.y < 0.0 {
                (Vec2::new(gap, row), Align2::LEFT_TOP)
            } else {
                (Vec2::new(gap, -row), Align2::LEFT_BOTTOM)
            };
            if let Some(texts) = texts.as_deref_mut() {
                // For a picture: SVG text, held at the port whatever font draws it.
                let baseline = match align.y() {
                    egui::Align::Min => 9.5,
                    egui::Align::Center => 3.8,
                    egui::Align::Max => -2.0,
                };
                let anchor = if align.x() == egui::Align::Max {
                    Anchor::End
                } else {
                    Anchor::Start
                };
                let at = at + offset + Vec2::new(0.0, baseline);
                let mut label = Text::new(at, port.label.clone(), crate::links::SMALL_SIZE, anchor);
                label.color = ink;
                texts.push(label);
                continue;
            }
            painter.text(at + offset, align, &port.label, small.clone(), ink);
        }
    }

    fn draw_arcs(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        paths: &[ArcPath],
        lines: &[Hopped],
        palette: &Palette,
    ) {
        for i in diagram::drawing_order(&self.net.arcs) {
            let (arc, path) = (&self.net.arcs[i], &paths[i]);
            if path.points.len() < 2 {
                continue;
            }
            let selected = self.is_selected(Selection::Arc(i));
            // A selected arc with a colour of its own keeps it, on a wide band: the colour is
            // chosen while the arc is selected.
            if selected && arc.color.is_some() {
                let band = Stroke::new(9.0, palette.accent.gamma_multiply(0.3));
                let points = lines[i].points.iter().map(|&p| tf.to_screen(p)).collect();
                painter.line(points, band);
            }
            let stroke = self.arc_stroke(i, palette);
            draw_arc(painter, tf, arc, path, &lines[i], stroke, palette);
        }
    }

    /// In the view of the net, the arcs of copies that go to places of their own: weak ones.
    fn draw_arcs_of_copies(&self, painter: &egui::Painter, tf: Transform, palette: &Palette) {
        if self.net.view != petri_core::View::Net {
            return;
        }
        let (from, arcs): (Vec<usize>, Vec<Arc>) =
            diagram::arcs_of_copies(&self.net).into_iter().unzip();
        if arcs.is_empty() {
            return;
        }
        let mut net = self.net.clone();
        net.arcs = arcs;
        let paths = diagram::arc_paths(&net);
        for (i, (arc, path)) in net.arcs.iter().zip(&paths).enumerate() {
            if path.points.len() < 2 {
                continue;
            }
            let selected = self.is_selected(Selection::Arc(from[i]));
            let color = if selected {
                palette.accent
            } else {
                (arc.color).map_or(palette.ink, crate::colors_ui::shown)
            };
            let stroke = Stroke::new(1.4, color.gamma_multiply(0.45));
            let line = Hopped {
                points: path.points.clone(),
                arcs: Vec::new(),
            };
            draw_arc(painter, tf, arc, path, &line, stroke, palette);
        }
    }

    fn draw_arc_preview(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        links: &Drawing,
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
        // A place in a folded object: from its port.
        let port = (links.ports.iter())
            .filter(|p| !from.visible(&self.net) && from == Node::Place(p.place))
            .map(|p| p.at)
            .min_by(|a, b| (a.distance_sq(pointer)).total_cmp(&b.distance_sq(pointer)));
        let start = port.unwrap_or_else(|| from.shape(&self.net).boundary_toward(pointer));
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
        let running = if self.mode == Mode::Simulate {
            self.sim.marking()
        } else {
            None
        };
        let shared = diagram::shared_places(&self.net);
        for node in diagram::nodes(&self.net) {
            if !node.visible(&self.net) {
                continue;
            }
            let selected = self.is_selected(Selection::Node(node)) || self.arc_from == Some(node);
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
                    let reference =
                        self.net.places[id.0 as usize].reference.is_some() || self.is_input(id);
                    if self.textbook {
                        // Places shared with other objects (ports) are shaded.
                        let port = reference || shared.contains(&id);
                        let fill = if port {
                            Color32::from_gray(0xc8)
                        } else {
                            palette.node_fill
                        };
                        painter.circle(center, radius, fill, Stroke::new(1.6, palette.ink));
                    } else if reference {
                        // A template's inputs are reference places in its instances.
                        // A reference place: a dashed circle, with the tokens of its place.
                        painter.circle_filled(center, radius, palette.node_fill);
                        painter.extend(dashed_circle(center, radius, outline, tf.scale(5.0)));
                    } else {
                        painter.circle(center, radius, palette.node_fill, outline);
                        if shared.contains(&id) {
                            // A place other objects use through reference places: a double
                            // outline.
                            let inner = Stroke::new(outline.width * 0.8, outline.color);
                            painter.circle_stroke(center, radius - tf.scale(2.2), inner);
                        }
                    }
                    let id = if self.mode == Mode::Simulate {
                        let shown = |o| self.sim.copy(&self.net, o) as usize - 1;
                        self.net.resolve_in(id, |o| Some(shown(o)))
                    } else {
                        self.net.resolve(id)
                    };
                    let tokens = match self.mode {
                        // In a figure the tokens of a shared place are drawn at its owner.
                        Mode::Edit if self.textbook && reference => 0,
                        Mode::Edit => self.net.places[id.0 as usize].initial_tokens,
                        Mode::Play => self.marking.get(id).unwrap_or(0),
                        Mode::Simulate => running
                            .as_ref()
                            .map_or(self.net.places[id.0 as usize].initial_tokens, |m| {
                                m.get(id).unwrap_or(0)
                            }),
                    };
                    draw_tokens(painter, tf, center, tokens, palette.ink);
                }
                Node::Transition(id) => {
                    let size = match node.shape(&self.net) {
                        geometry::NodeShape::Box { half, .. } => half * 2.0,
                        geometry::NodeShape::Circle { radius, .. } => Vec2::splat(radius * 2.0),
                    };
                    let rect = Rect::from_center_size(center, size * tf.view.zoom);
                    let rank = enabled.iter().position(|&t| t == id);
                    let fill = match rank {
                        Some(0) => palette.preferred,
                        Some(_) => palette.enabled,
                        None if self.mode == Mode::Simulate && self.sim.firing_count(id) > 0 => {
                            palette.preferred
                        }
                        None => palette.bar,
                    };
                    painter.rect_filled(rect, tf.scale(1.5), fill);
                    if palette.bar_outlined && fill == palette.bar {
                        painter.rect_stroke(
                            rect,
                            tf.scale(1.5),
                            Stroke::new(1.5, palette.ink),
                            StrokeKind::Inside,
                        );
                    }
                    if self.mode == Mode::Simulate {
                        draw_firings(painter, tf, rect, self.sim.firing_count(id) as u64, palette);
                    }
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
            let transition = &self.net.transitions[id.0 as usize];
            let all = self.show_zero_parameters;
            // What the copies of its object differ in is called by the parameter's name, or in
            // a run, has the value of the copy shown.
            let (delay, priority) = self.of_copies(id);
            if let Some(delay) = delay {
                lines.push((delay, true));
            } else if all || transition.delay.mean() != 0.0 {
                lines.push((delay_text(&transition.delay), true));
            }
            // A priority of 0 too where it decides a conflict, as against a higher one.
            if let Some(priority) = priority {
                lines.push((priority, true));
            } else if all || transition.priority != 0 || diagram::priority_decides(&self.net, id) {
                lines.push((format!("p = {}", transition.priority), true));
            }
            #[allow(clippy::float_cmp)]
            if all || transition.probability != 1.0 {
                lines.push((format!("r = {}", transition.probability), true));
            }
            if let Some(dynamic) = self.dynamic_priority(id) {
                lines.push((format!("D = {}", signed(dynamic)), true));
            }
        }
        lines
    }

    /// The lines of the delay and the priority of `t` where the copies of an object around it
    /// have some of their own.
    fn of_copies(&self, t: TransitionId) -> (Option<String>, Option<String>) {
        use petri_core::{Element, ParameterTarget, ParameterValue};
        let (mut delay, mut priority) = (None, None);
        let transition = &self.net.transitions[t.0 as usize];
        let around = (transition.object.into_iter()).chain(
            transition
                .object
                .into_iter()
                .flat_map(|o| self.net.ancestors(o)),
        );
        for o in around {
            if self.net.objects[o.0 as usize].copies.is_empty() {
                continue;
            }
            for (parameter, own) in self.net.copy_values(o) {
                if own.element != Element::Transition(t) {
                    continue;
                }
                let shown = (self.mode == Mode::Simulate).then(|| {
                    let copy = self.sim.copy(&self.net, o) as usize - 1;
                    own.values.get(copy).copied().flatten()
                });
                match parameter.target {
                    ParameterTarget::Delay { .. } => {
                        let laws: Vec<_> = std::iter::once(&transition.delay)
                            .chain(own.values.iter().flatten().filter_map(|v| match v {
                                ParameterValue::Delay(d) => Some(d),
                                _ => None,
                            }))
                            .collect();
                        delay = Some(match shown {
                            None => delay_named(&laws, &parameter.name),
                            Some(Some(ParameterValue::Delay(d))) => delay_text(d),
                            Some(_) => delay_text(&transition.delay),
                        });
                    }
                    ParameterTarget::Priority { .. } => {
                        priority = Some(match shown {
                            None => format!("p = {}", parameter.name),
                            Some(Some(ParameterValue::Number(n))) => format!("p = {n}"),
                            Some(_) => format!("p = {}", transition.priority),
                        });
                    }
                    _ => {}
                }
            }
        }
        (delay, priority)
    }

    /// The dynamic priority of `t` in the marking shown, while running and if an arc gives it
    /// one. It decides a conflict before the static priority.
    fn dynamic_priority(&self, t: TransitionId) -> Option<i64> {
        let running;
        let marking = match self.mode {
            Mode::Edit => return None,
            Mode::Play => &self.marking,
            Mode::Simulate => {
                running = self.sim.marking()?;
                &running
            }
        };
        let weighs = self.net.arcs.iter().any(|a| {
            a.transition == t
                && a.direction == Direction::Input
                && self
                    .registry
                    .get(&a.kind)
                    .is_some_and(|k| k.priority_bonus(a.weight, 1) != 0)
        });
        if !weighs {
            return None;
        }
        self.net.dynamic_priority(t, marking, &self.registry).ok()
    }

    /// Draws the labels, or with `texts`, puts them there (for a picture: SVG text keeps its
    /// alignment whatever font draws it). Returns where they are.
    fn draw_labels(
        &self,
        painter: &egui::Painter,
        tf: Transform,
        paths: &[ArcPath],
        palette: &Palette,
        mut texts: Option<&mut Vec<crate::export::Text>>,
    ) -> Vec<labels::Label> {
        let (big, little) = if self.textbook {
            (11.5, 10.5)
        } else {
            (13.0, 10.5)
        };
        let font = FontId::proportional(tf.scale(big).clamp(7.0, 28.0));
        // Delay and priority are smaller than the name.
        let small = FontId::proportional(tf.scale(little).clamp(6.0, 23.0));
        let galleys = |node: Node| -> Vec<std::sync::Arc<egui::Galley>> {
            self.label_lines(node)
                .into_iter()
                .map(|(text, weak)| {
                    let (color, font) = if weak {
                        (palette.weak, small.clone())
                    } else {
                        (palette.ink, font.clone())
                    };
                    painter.layout_no_wrap(text, font, color)
                })
                .collect()
        };
        let size_of = |node: Node| {
            let lines = galleys(node);
            let width = lines.iter().map(|g| g.size().x).fold(0.0, f32::max);
            let height: f32 = lines.iter().map(|g| g.size().y).sum();
            Vec2::new(width, height) / tf.view.zoom
        };
        let labels = labels::place(&self.net, paths, size_of);
        for label in &labels {
            let rect =
                Rect::from_min_max(tf.to_screen(label.rect.min), tf.to_screen(label.rect.max));
            let mut y = rect.min.y;
            for (galley, (_, weak)) in galleys(label.node)
                .into_iter()
                .zip(self.label_lines(label.node))
            {
                let width = galley.size().x;
                let x = if label.direction.x < 0.0 {
                    rect.max.x - width
                } else if label.direction.x > 0.0 {
                    rect.min.x
                } else {
                    rect.center().x - width / 2.0
                };
                let height = galley.size().y;
                if let Some(texts) = texts.as_deref_mut() {
                    let (anchor, at) = if label.direction.x < 0.0 {
                        (crate::export::Anchor::End, rect.max.x)
                    } else if label.direction.x > 0.0 {
                        (crate::export::Anchor::Start, rect.min.x)
                    } else {
                        (crate::export::Anchor::Middle, rect.center().x)
                    };
                    let baseline = galley
                        .rows
                        .first()
                        .and_then(|r| r.row.glyphs.first().map(|g| r.pos.y + g.pos.y))
                        .unwrap_or(height * 0.8);
                    texts.push(crate::export::Text {
                        at: Pos2::new(at, y + baseline),
                        text: galley.job.text.clone(),
                        size: galley
                            .job
                            .sections
                            .first()
                            .map_or(13.0, |s| s.format.font_id.size),
                        anchor,
                        bold: false,
                        italic: weak && self.textbook,
                        color: if weak { palette.weak } else { palette.ink },
                        suffix: None,
                    });
                } else {
                    painter.galley(Pos2::new(x, y), galley, palette.ink);
                }
                y += height;
            }
        }
        labels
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

/// The origin of the grid: its two axes a little stronger than the grid, and a small sight at
/// (0, 0), drawn at any zoom.
fn draw_origin(painter: &egui::Painter, rect: Rect, tf: Transform, palette: &Palette) {
    let o = tf.to_screen(Pos2::ZERO);
    let axis = Stroke::new(1.0, palette.weak.gamma_multiply(0.3));
    if rect.x_range().contains(o.x) {
        painter.vline(o.x, rect.y_range(), axis);
    }
    if rect.y_range().contains(o.y) {
        painter.hline(rect.x_range(), o.y, axis);
    }
    if rect.expand(12.0).contains(o) {
        let sight = Stroke::new(1.5, palette.weak);
        painter.circle_stroke(o, 5.0, sight);
        painter.hline((o.x - 10.0)..=(o.x + 10.0), o.y, sight);
        painter.vline(o.x, (o.y - 10.0)..=(o.y + 10.0), sight);
    }
}

/// Firings in progress, drawn on the transition's bar: one dot each, up to three along the bar,
/// more as a number. (A firing takes tokens from all its input places at once, so it is one
/// dot, however many tokens it took.)
fn draw_firings(
    painter: &egui::Painter,
    tf: Transform,
    bar: Rect,
    firings: u64,
    palette: &Palette,
) {
    if firings == 0 {
        return;
    }
    let along = if bar.height() >= bar.width() {
        Vec2::Y
    } else {
        Vec2::X
    };
    if firings <= 3 {
        #[allow(clippy::cast_precision_loss)]
        let first = -(firings as f32 - 1.0) / 2.0;
        for i in 0..firings {
            #[allow(clippy::cast_precision_loss)]
            let offset = (first + i as f32) * tf.scale(9.0);
            painter.circle_filled(
                bar.center() + along * offset,
                tf.scale(2.6),
                palette.background,
            );
        }
    } else {
        let size = tf.scale(10.0).clamp(6.0, 24.0);
        let count = crate::numbers::compact(firings);
        painter.add(firings_label(painter, bar, count, size, palette.background));
    }
}

/// The number of firings in progress inside a transition's bar: short (`456`, `1.2k`), along the
/// bar (read upwards in an upright one), and smaller than `size` if it would not fit.
fn firings_label(
    painter: &egui::Painter,
    bar: Rect,
    text: String,
    size: f32,
    color: Color32,
) -> egui::epaint::TextShape {
    let upright = bar.height() > bar.width();
    let (long, short) = if upright {
        (bar.height(), bar.width())
    } else {
        (bar.width(), bar.height())
    };
    // Glyphs a little smaller than the font's line keep clear of the bar's sides.
    let mut size = size.min(short * 0.9);
    let mut galley = painter.layout_no_wrap(text.clone(), FontId::proportional(size), color);
    let room = long * 0.85;
    if galley.size().x > room {
        size *= room / galley.size().x;
        galley = painter.layout_no_wrap(text, FontId::proportional(size), color);
    }
    let angle = if upright {
        -std::f32::consts::FRAC_PI_2
    } else {
        0.0
    };
    egui::epaint::TextShape::new(bar.center() - galley.size() / 2.0, galley, color)
        .with_angle_and_anchor(angle, Align2::CENTER_CENTER)
}

/// The delay under a transition, as in the coursework figures: `d = 2`, `d = exp(2)`,
/// `d = unif(3, 1)`, `d = norm(5, 1)`, `d = erl(4, 3)` (mean, phases), `d = emp(0…10)`.
pub(crate) fn delay_text(delay: &Delay) -> String {
    match delay {
        Delay::Constant { value } => format!("d = {value}"),
        Delay::Uniform { mean, spread: 0.0 } => format!("d = {mean}"),
        Delay::Uniform { mean, spread } => format!("d = unif({mean}, {spread})"),
        Delay::Exponential { mean } => format!("d = exp({mean})"),
        Delay::Normal {
            mean,
            deviation: 0.0,
        } => format!("d = {mean}"),
        Delay::Normal { mean, deviation } => format!("d = norm({mean}, {deviation})"),
        Delay::Erlang { mean, shape } => format!("d = erl({mean}, {shape})"),
        Delay::Empirical { points } => match (points.first(), points.last()) {
            (Some(a), Some(b)) => format!("d = emp({}…{})", a[0], b[0]),
            _ => "d = emp()".to_owned(),
        },
    }
}

/// The delay of a transition whose copies have laws `laws`: with the name of the parameter in
/// place of the mean where they differ in nothing else, as `d = exp(t)`.
fn delay_named(laws: &[&Delay], name: &str) -> String {
    let first = laws.first().and_then(|d| d.with_mean(0.0));
    let alike = first.is_some() && laws.iter().all(|d| d.with_mean(0.0) == first);
    match laws.first() {
        Some(Delay::Uniform { spread, .. }) if alike && *spread != 0.0 => {
            format!("d = unif({name}, {spread})")
        }
        Some(Delay::Exponential { .. }) if alike => format!("d = exp({name})"),
        Some(Delay::Normal { deviation, .. }) if alike && *deviation != 0.0 => {
            format!("d = norm({name}, {deviation})")
        }
        Some(Delay::Erlang { shape, .. }) if alike => format!("d = erl({name}, {shape})"),
        _ => format!("d = {name}"),
    }
}

/// Where the dots of `tokens` tokens go, relative to the place's centre, in diagram units;
/// empty above nine (then the number is drawn instead).
fn token_dots(tokens: u64) -> Vec<Vec2> {
    let fixed: &[(f32, f32)] = match tokens {
        1 => &[(0.0, 0.0)],
        2 => &[(-5.0, 0.0), (5.0, 0.0)],
        3 => &[(0.0, -5.0), (-5.0, 4.0), (5.0, 4.0)],
        4 => &[(-5.0, -5.0), (5.0, -5.0), (-5.0, 5.0), (5.0, 5.0)],
        5 => &[
            (-6.0, -6.0),
            (6.0, -6.0),
            (0.0, 0.0),
            (-6.0, 6.0),
            (6.0, 6.0),
        ],
        _ => &[],
    };
    if !fixed.is_empty() {
        return fixed.iter().map(|&(x, y)| Vec2::new(x, y)).collect();
    }
    // 6–9: a ring (six or eight dots, starting at the top), with one in the middle for 7 and 9.
    let (ring, middle, radius) = match tokens {
        6 => (6, false, 8.5),
        7 => (6, true, 9.0),
        8 => (8, false, 9.5),
        9 => (8, true, 10.0),
        _ => return Vec::new(),
    };
    let mut dots: Vec<Vec2> = (0..ring)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let angle =
                std::f32::consts::TAU * i as f32 / ring as f32 - std::f32::consts::FRAC_PI_2;
            Vec2::angled(angle) * radius
        })
        .collect();
    if middle {
        dots.push(Vec2::ZERO);
    }
    dots
}

/// Up to nine tokens are drawn as dots, more as a number.
fn draw_tokens(painter: &egui::Painter, tf: Transform, center: Pos2, tokens: u64, color: Color32) {
    if tokens == 0 {
        return;
    }
    let dots = token_dots(tokens);
    if dots.is_empty() {
        // Short text, so that it fits the circle: 1.5k, 100M, …
        let text = crate::numbers::compact(tokens);
        let size = match text.chars().count() {
            0..=2 => 13.0,
            3 => 11.5,
            _ => 10.0,
        };
        painter.text(
            center,
            Align2::CENTER_CENTER,
            text,
            FontId::proportional(tf.scale(size).clamp(6.0, 30.0)),
            color,
        );
        return;
    }
    let radius = if tokens > 5 { 2.6 } else { 3.2 };
    for dot in dots {
        painter.circle_filled(center + dot * tf.view.zoom, tf.scale(radius), color);
    }
}

/// The arcs of `line` over the lines it crosses, solid on a dashed line too; `points` are its
/// points on the screen.
fn draw_hops(painter: &egui::Painter, line: &Hopped, points: &[Pos2], stroke: Stroke) {
    for arc in &line.arcs {
        painter.line(points[arc.clone()].to_vec(), stroke);
    }
}

/// Draws one arc, its kind shown by the line and the end (see [`draw_arc_line`]); a kind the
/// editor has no style for is drawn as standard with its name next to it.
fn draw_arc(
    painter: &egui::Painter,
    tf: Transform,
    arc: &Arc,
    path: &ArcPath,
    line: &Hopped,
    stroke: Stroke,
    palette: &Palette,
) {
    let kind = match arc.direction {
        Direction::Input => arc.kind.as_str(),
        Direction::Output => "standard",
    };
    let points: Vec<Pos2> = line.points.iter().map(|&p| tf.to_screen(p)).collect();
    draw_hops(painter, line, &points, stroke);
    let dir = path.end_direction;
    let normal = path.label_direction.rot90();
    let styled = draw_arc_line(
        painter,
        points,
        dir,
        kind,
        arc.weight,
        tf.view.zoom,
        stroke,
        palette.background,
    );
    if !styled {
        painter.text(
            tf.to_screen(path.label) - normal * tf.scale(10.0),
            Align2::CENTER_CENTER,
            kind,
            FontId::proportional(tf.scale(11.0).clamp(7.0, 20.0)),
            palette.weak,
        );
    }

    // A dynamic-priority arc shows its weight in the circle on the line.
    if arc.weight != 1 && kind != "dynamic-priority" {
        painter.text(
            tf.to_screen(path.label) + normal * tf.scale(10.0),
            Align2::CENTER_CENTER,
            arc.weight.to_string(),
            FontId::proportional(tf.scale(12.0).clamp(7.0, 24.0)),
            stroke.color,
        );
    }
}

/// Draws an arc's line and end in the style of its kind; `points` in screen pixels, `dir` the
/// unit direction at the end, `scale` the zoom. Returns `false` for a kind without its own style
/// (drawn as standard).
///
/// standard — solid, filled arrowhead; inhibitor — solid, small open circle;
/// information — dashed, filled arrowhead; hold — dashed, two open chevrons;
/// dynamic-priority — dash-dot, open arrowhead, the signed weight in a circle in the middle
/// (`+` and `−` for ±1).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_arc_line(
    painter: &egui::Painter,
    mut points: Vec<Pos2>,
    dir: Vec2,
    kind: &str,
    weight: i64,
    scale: f32,
    stroke: Stroke,
    background: Color32,
) -> bool {
    let (Some(&start), Some(&tip)) = (points.first(), points.last()) else {
        return true;
    };
    let halfway = geometry::middle(&points);
    let normal = dir.rot90();
    let head = 10.0 * scale;
    let wing = 4.5 * scale;
    let base = tip - dir * head;
    let filled_head = |painter: &egui::Painter| {
        painter.add(Shape::convex_polygon(
            vec![tip, base + normal * wing, base - normal * wing],
            stroke.color,
            Stroke::NONE,
        ));
    };
    // An open arrowhead with its point at `at`.
    let chevron = |painter: &egui::Painter, at: Pos2| {
        let back = at - dir * head;
        painter.add(Shape::line(
            vec![back + normal * wing * 1.2, at, back - normal * wing * 1.2],
            stroke,
        ));
    };
    let dashed = |painter: &egui::Painter, points: &[Pos2]| {
        painter.extend(Shape::dashed_line(points, stroke, 4.5 * scale, 3.5 * scale));
    };
    let set_end = |points: &mut Vec<Pos2>, end: Pos2| {
        if let Some(last) = points.last_mut() {
            *last = end;
        }
    };

    match kind {
        "inhibitor" => {
            let radius = 4.5 * scale;
            let center = tip - dir * radius;
            set_end(&mut points, center - dir * radius);
            painter.line(points, stroke);
            painter.circle(center, radius, background, stroke);
        }
        "information" => {
            set_end(&mut points, base);
            dashed(painter, &points);
            filled_head(painter);
        }
        "hold" => {
            dashed(painter, &points);
            chevron(painter, tip);
            chevron(painter, tip - dir * 6.0 * scale);
        }
        "dynamic-priority" => {
            painter.extend(Shape::dashed_line_with_offset(
                &points,
                stroke,
                &[8.0 * scale, 1.5 * scale],
                &[3.0 * scale, 3.0 * scale],
                0.0,
            ));
            chevron(painter, tip);
            let sign = if weight < 0 { '\u{2212}' } else { '+' };
            let text = match weight.unsigned_abs() {
                1 => sign.to_string(),
                n => format!("{sign}{n}"),
            };
            let short = text.chars().count() == 1;
            let middle = halfway.map_or(start, |(p, _)| p);
            let radius = if short { 6.5 } else { 9.0 } * scale;
            painter.circle(
                middle,
                radius,
                background,
                Stroke::new(stroke.width * 0.8, stroke.color),
            );
            painter.text(
                middle,
                Align2::CENTER_CENTER,
                text,
                FontId::proportional(if short { 11.0 } else { 9.0 } * scale),
                stroke.color,
            );
        }
        other => {
            set_end(&mut points, base);
            painter.line(points, stroke);
            filled_head(painter);
            return other == "standard";
        }
    }
    true
}

/// A dashed circle, for reference places.
fn dashed_circle(center: Pos2, radius: f32, stroke: Stroke, dash: f32) -> Vec<Shape> {
    let circumference = std::f32::consts::TAU * radius;
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let steps = ((circumference / dash).round() as usize).max(8) * 2;
    let points: Vec<Pos2> = (0..=steps)
        .map(|i| {
            #[allow(clippy::cast_precision_loss)]
            let angle = i as f32 / steps as f32 * std::f32::consts::TAU;
            center + Vec2::angled(angle) * radius
        })
        .collect();
    points
        .windows(2)
        .step_by(2)
        .map(|w| Shape::line_segment([w[0], w[1]], stroke))
        .collect()
}

/// `n` with a real minus sign.
fn signed(n: i64) -> String {
    if n < 0 {
        format!("\u{2212}{}", n.unsigned_abs())
    } else {
        n.to_string()
    }
}

#[cfg(test)]
mod firings_tests {
    use super::*;

    /// The rectangles of the label of `text` in bars of these sizes.
    fn labels(text: &str, bars: &[Vec2]) -> Vec<(Rect, Rect)> {
        let ctx = egui::Context::default();
        let mut found = Vec::new();
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            for &size in bars {
                let bar = Rect::from_center_size(Pos2::new(200.0, 200.0), size);
                let label = firings_label(ui.painter(), bar, text.into(), 24.0, Color32::BLACK);
                found.push((bar, label.visual_bounding_rect()));
            }
        });
        output.textures_delta.clear();
        found
    }

    #[test]
    fn the_count_of_firings_stays_inside_the_bar() {
        // Upright and lying bars, from the usual size to a small one, and a short count.
        let bars = [
            Vec2::new(15.0, 50.0),
            Vec2::new(8.0, 30.0),
            Vec2::new(50.0, 15.0),
            Vec2::new(30.0, 8.0),
        ];
        for text in ["456", "1.2k", "999E", "8"] {
            for (bar, label) in labels(text, &bars) {
                assert!(
                    label.width() > 0.0 && label.height() > 0.0,
                    "{text} not drawn"
                );
                assert!(
                    bar.contains_rect(label),
                    "{text}: {label:?} outside {bar:?}"
                );
            }
        }
    }

    #[test]
    fn the_count_runs_along_an_upright_bar() {
        let [(_, label)] = labels("456", &[Vec2::new(15.0, 50.0)])[..] else {
            unreachable!()
        };
        assert!(label.height() > label.width(), "{label:?}");
    }
}

#[cfg(test)]
mod key_tests {
    use petri_core::Direction;

    use super::*;
    use crate::diagram::{add_place, add_transition, connect};

    fn press(app: &mut App, key: Key, modifiers: Modifiers) {
        let input = egui::RawInput {
            events: vec![egui::Event::Key {
                key,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let mut output = ctx.run_ui(input, |ui| app.canvas(ui));
        output.textures_delta.clear();
    }

    /// P1 → T1 → P2.
    fn chain() -> App {
        let mut app = App::default();
        let p = add_place(&mut app.net, Pos2::new(0.0, 0.0));
        let t = add_transition(&mut app.net, Pos2::new(100.0, 0.0));
        let q = add_place(&mut app.net, Pos2::new(200.0, 0.0));
        connect(&mut app.net, p, t, "standard");
        connect(&mut app.net, t, q, "standard");
        app
    }

    #[test]
    fn r_reverses_arcs_and_turns_transitions() {
        let mut app = chain();
        app.selection = vec![Selection::Arc(0)];
        press(&mut app, Key::R, Modifiers::NONE);
        assert_eq!(app.net.arcs[0].direction, Direction::Output);
        press(&mut app, Key::R, Modifiers::NONE);
        assert_eq!(app.net.arcs[0].direction, Direction::Input);

        // With nodes selected the arcs stay as they are.
        let before = app.net.transitions[0].orientation;
        app.selection = diagram::select_all(&app.net);
        press(&mut app, Key::R, Modifiers::NONE);
        assert_ne!(app.net.transitions[0].orientation, before);
        assert_eq!(app.net.arcs[0].direction, Direction::Input);
    }

    #[test]
    fn plus_and_minus_change_tokens_and_weights() {
        let mut app = chain();
        app.selection = vec![Selection::Node(Node::Place(petri_core::PlaceId(0)))];
        press(&mut app, Key::Plus, Modifiers::NONE);
        press(&mut app, Key::Plus, Modifiers::SHIFT);
        press(&mut app, Key::Equals, Modifiers::NONE);
        assert_eq!(app.net.places[0].initial_tokens, 3);
        for _ in 0..5 {
            press(&mut app, Key::Minus, Modifiers::NONE);
        }
        assert_eq!(app.net.places[0].initial_tokens, 0);
        assert_eq!(app.net.arcs[0].weight, 1);

        app.selection = vec![Selection::Arc(0), Selection::Arc(1)];
        press(&mut app, Key::Plus, Modifiers::NONE);
        assert_eq!((app.net.arcs[0].weight, app.net.arcs[1].weight), (2, 2));
        press(&mut app, Key::Minus, Modifiers::NONE);
        press(&mut app, Key::Minus, Modifiers::NONE);
        assert_eq!(app.net.arcs[0].weight, 1, "at least 1");

        // A dynamic priority may be negative, and is never zero.
        app.net.arcs[0].kind = "dynamic-priority".into();
        press(&mut app, Key::Minus, Modifiers::NONE);
        assert_eq!((app.net.arcs[0].weight, app.net.arcs[1].weight), (-1, 1));

        // A value taken from a parameter is not changed here.
        app.net.places[0].tokens_symbol = Some("N".into());
        app.selection = vec![Selection::Node(Node::Place(petri_core::PlaceId(0)))];
        press(&mut app, Key::Plus, Modifiers::NONE);
        assert_eq!(app.net.places[0].initial_tokens, 0);
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::*;

    /// Runs the canvas for one frame at `time` with `events`.
    fn frame(app: &mut App, ctx: &egui::Context, time: f64, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))),
            time: Some(time),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.canvas(ui));
        output.textures_delta.clear();
    }

    fn key(pressed: bool) -> egui::Event {
        egui::Event::Key {
            key: Key::A,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        }
    }

    /// Presses A at the middle, moves to `to` (from the wheel's middle) and releases A after
    /// `held` seconds. Returns the app.
    fn hold_a(held: f64, to: impl Fn(Pos2, usize) -> Pos2) -> App {
        let ctx = egui::Context::default();
        let mut app = App::new(egui::ThemePreference::Light, Vec::new());
        let start = Pos2::new(500.0, 350.0);
        frame(&mut app, &ctx, 0.0, vec![egui::Event::PointerMoved(start)]);
        frame(&mut app, &ctx, 0.01, vec![key(true)]);
        let center = app.wheel.expect("A brings up the wheel").center;
        let kinds = app.registry.ids().count();
        let target = to(center, kinds);
        frame(
            &mut app,
            &ctx,
            held / 2.0,
            vec![egui::Event::PointerMoved(target)],
        );
        frame(&mut app, &ctx, held, Vec::new());
        frame(&mut app, &ctx, held + 0.01, vec![key(false)]);
        assert!(app.wheel.is_none(), "the wheel goes when A is released");
        app
    }

    #[test]
    fn releasing_a_over_a_kind_of_the_wheel_chooses_it() {
        let kinds: Vec<&str> = petri_core::ArcKindRegistry::with_builtins().ids().collect();
        let i = kinds.iter().position(|&k| k == "inhibitor").unwrap();
        let app = hold_a(0.5, |c, n| crate::arc_wheel::slot(c, i, n));
        assert_eq!(app.arc_kind, "inhibitor");
        assert_eq!(app.tool, Tool::Arc);
    }

    #[test]
    fn releasing_a_in_the_middle_or_a_tap_keeps_the_kind() {
        let kinds: Vec<&str> = petri_core::ArcKindRegistry::with_builtins().ids().collect();
        let i = kinds.iter().position(|&k| k == "inhibitor").unwrap();
        let middle = hold_a(0.5, |c, _| c);
        assert_eq!(middle.arc_kind, "standard");
        // A tap is too short for the wheel: the pointer's way does not count.
        let tap = hold_a(0.1, |c, n| crate::arc_wheel::slot(c, i, n));
        assert_eq!(tap.arc_kind, "standard");
        assert_eq!(tap.tool, Tool::Arc);
    }
}

#[cfg(test)]
mod link_tests {
    use petri_core::{Net, Side, View as NetView};

    use super::*;
    use crate::diagram::{add_place, add_reference, make_object};

    /// A place shared by two other objects, folded: (the app, the references in them).
    fn app() -> (App, PlaceId, PlaceId) {
        let mut net = Net::new("star");
        let shared = add_place(&mut net, Pos2::new(200.0, 100.0));
        make_object(&mut net, &[shared]);
        let Node::Place(shared) = shared else {
            unreachable!()
        };
        let mut references = Vec::new();
        for (x, y) in [(600.0, 100.0), (600.0, 400.0)] {
            let seed = add_place(&mut net, Pos2::new(x, y));
            let o = make_object(&mut net, &[seed]);
            let r = add_reference(&mut net, shared, Some(o));
            Node::Place(r).set_position(&mut net, Pos2::new(x, y));
            references.push(r);
        }
        crate::views::show(&mut net, NetView::Folded);
        let mut app = App::default();
        app.net = net;
        app.view = View {
            pan: Vec2::ZERO,
            zoom: 1.0,
        };
        (app, references[0], references[1])
    }

    fn frame(app: &mut App, ctx: &egui::Context, events: Vec<egui::Event>) {
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1000.0, 700.0))),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| app.canvas(ui));
        output.textures_delta.clear();
    }

    /// Presses at `from`, moves by steps to `to` and lets go (points of the diagram).
    fn drag(app: &mut App, from: Pos2, to: Pos2) {
        let ctx = egui::Context::default();
        frame(app, &ctx, Vec::new());
        // Where the canvas begins in the window.
        let shift = app
            .canvas_center
            .map_or(Vec2::ZERO, |c| Pos2::new(500.0, 350.0) - c);
        let button = |pos: Pos2, pressed: bool| egui::Event::PointerButton {
            pos: pos + shift,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        frame(app, &ctx, vec![egui::Event::PointerMoved(from + shift)]);
        frame(app, &ctx, vec![button(from, true)]);
        for k in 1..=4_u8 {
            let at = from.lerp(to, f32::from(k) / 4.0);
            frame(app, &ctx, vec![egui::Event::PointerMoved(at + shift)]);
        }
        frame(app, &ctx, vec![button(to, false)]);
        frame(app, &ctx, Vec::new());
    }

    fn press(app: &mut App, key: Key) {
        let event = |pressed| egui::Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers: Modifiers::NONE,
        };
        let ctx = egui::Context::default();
        frame(app, &ctx, Vec::new());
        frame(app, &ctx, vec![event(true), event(false)]);
    }

    fn line(app: &App, r: PlaceId) -> Vec<Pos2> {
        let frames = diagram::frames(&app.net);
        let drawing = crate::links::drawing(&app.net, &frames);
        drawing.line(r).unwrap().points.clone()
    }

    #[test]
    fn the_mouse_bends_a_link_moves_its_port_and_takes_it_to_another_place() {
        let (mut app, a, b) = app();
        let points = line(&app, a);
        let middle = points[0].lerp(points[1], 0.5);
        drag(&mut app, middle, Pos2::new(middle.x, 40.0));
        assert_eq!(app.selection, [Selection::Link(a)]);
        assert_eq!(line(&app, a).len(), 3);
        assert_eq!(line(&app, a)[1].y, 40.0);

        // Its end, along the box: an output of its own under the box.
        let end = *line(&app, a).last().unwrap();
        let bottom = Pos2::new(180.0, 140.0);
        drag(&mut app, end, bottom);
        let route = &app.net.places[a.0 as usize].line.folded;
        assert_eq!(route.to.map(|s| s.side), Some(Side::Bottom));
        // Of `b`, the port stays where it was.
        assert!(app.net.places[b.0 as usize].line.is_empty());

        // Let go over the other reference's port: the line goes there.
        let end = *line(&app, a).last().unwrap();
        let port = line(&app, b)[0];
        drag(&mut app, end, port);
        assert_eq!(app.net.link_end(a), Some(b));
        assert_eq!(app.net.resolve(a), app.net.resolve(b));
        assert!(app.drag.is_none() && app.link_drag.is_empty());
    }

    /// The box of the selected object goes with the mouse: only the edge dragged moves, and a port
    /// put somewhere stays there.
    #[test]
    fn the_mouse_stretches_a_folded_box() {
        let (mut app, a, _) = app();
        app.net.places[a.0 as usize].line.folded.to = Some(petri_core::PortSpot {
            side: Side::Bottom,
            along: 20.0,
        });
        let shared = petri_core::ObjectId(0);
        let rect = |app: &App| diagram::frames(&app.net)[0].rect;
        let least = rect(&app);
        let port = *line(&app, a).last().unwrap();
        let size = |app: &App| app.net.objects[0].folded_size;

        // Not selected, it moves.
        let right = Pos2::new(least.max.x, least.min.y + 10.0);
        drag(&mut app, right, right + Vec2::new(40.0, 0.0));
        assert_eq!(rect(&app), least.translate(Vec2::new(40.0, 0.0)));
        assert_eq!(size(&app), None);
        app.selection = vec![Selection::Object(shared)];
        let start = rect(&app);
        let port = port + Vec2::new(40.0, 0.0);

        // Each edge and corner, there and by an odd number of squares.
        for (from, by) in [
            (
                Pos2::new(start.max.x, start.min.y + 10.0),
                Vec2::new(100.0, 0.0),
            ),
            (
                Pos2::new(start.min.x, start.min.y + 10.0),
                Vec2::new(-60.0, 0.0),
            ),
        ] {
            let before = rect(&app);
            drag(&mut app, from, from + by);
            let after = rect(&app);
            let mut want = before;
            if by.x > 0.0 {
                want.max.x += by.x;
            } else {
                want.min.x += by.x;
            }
            assert_eq!(after, want);
            let at = *line(&app, a).last().unwrap();
            assert!((at.x - port.x).abs() < 3.0, "{at:?} {port:?}");
        }
        let before = rect(&app);
        drag(
            &mut app,
            before.left_top(),
            before.left_top() - Vec2::new(20.0, 40.0),
        );
        let after = rect(&app);
        assert_eq!(after.max, before.max);
        assert_eq!(after.min, before.min - Vec2::new(20.0, 40.0));

        // As far as it goes back: the size is the program's again, the other corner stays.
        drag(&mut app, after.left_top(), after.right_bottom());
        assert_eq!(rect(&app).size(), least.size());
        assert_eq!(rect(&app).max, after.max);
        assert_eq!(size(&app), None);
        assert!(app.drag.is_none());
    }

    #[test]
    fn a_click_on_a_crossing_selects_it_for_a_style_of_its_own() {
        let mut app = App::default();
        app.crossings = CrossingStyle::Dots;
        for (y, z) in [(200.0, 400.0), (400.0, 200.0)] {
            let p = add_place(&mut app.net, Pos2::new(200.0, y));
            let t = diagram::add_transition(&mut app.net, Pos2::new(500.0, z));
            diagram::connect(&mut app.net, p, t, "standard");
        }
        app.view = View {
            pan: Vec2::ZERO,
            zoom: 1.0,
        };
        let at = app.crossings_shown()[0].at;
        // One arc selected first: the crossing takes its place.
        app.selection = vec![Selection::Arc(1)];
        drag(&mut app, at, at);
        let (lines, nth) = app.selected_crossing().unwrap();
        assert!(app.selection.is_empty());
        let style = |app: &App| app.crossings_shown()[0].style;
        assert_eq!(style(&app), CrossingStyle::Dots);
        app.net.set_crossing(lines, nth, Some(CrossingStyle::Plain));
        assert_eq!(style(&app), CrossingStyle::Plain);
        // In that view only.
        app.net.view = NetView::Net;
        assert_eq!(style(&app), CrossingStyle::Dots);
        app.net.view = NetView::Objects;

        // It goes along with a copy of its arcs, and stays theirs when others are deleted.
        let all = diagram::select_all(&app.net);
        let copy = diagram::extract(&app.net, &all);
        diagram::merge(&mut app.net, &copy, Vec2::new(0.0, 500.0));
        assert_eq!(app.net.crossings.len(), 2);
        let first = [
            Selection::Node(Node::Place(PlaceId(0))),
            Selection::Node(Node::Transition(TransitionId(0))),
        ];
        diagram::delete_all(&mut app.net, &first);
        assert_eq!(app.net.crossings.len(), 1);
        let left = app.crossings_shown();
        assert_eq!((left.len(), left[0].style), (1, CrossingStyle::Plain));
        press(&mut app, Key::Escape);
        assert_eq!(app.selected_crossing(), None);
        app.net.arcs.clear();
        app.net.tidy_crossings();
        assert!(app.net.crossings.is_empty());
    }

    #[test]
    fn the_mouse_bends_an_arc_in_each_view_and_a_flat_bend_goes() {
        let mut net = Net::new("arc");
        let p = add_place(&mut net, Pos2::new(200.0, 200.0));
        let t = diagram::add_transition(&mut net, Pos2::new(500.0, 200.0));
        diagram::connect(&mut net, p, t, "standard");
        make_object(&mut net, &[p, t]);
        crate::views::show(&mut net, NetView::Net);
        let mut app = App::default();
        app.net = net;
        app.view = View {
            pan: Vec2::ZERO,
            zoom: 1.0,
        };
        drag(&mut app, Pos2::new(350.0, 200.0), Pos2::new(350.0, 100.0));
        assert_eq!(app.selection, [Selection::Arc(0)]);
        let bends = |app: &App| diagram::bends(&app.net, &app.net.arcs[0]);
        assert_eq!(bends(&app), [Pos2::new(350.0, 100.0)]);
        // The transition alone: the bend stays. With its place: it goes along.
        drag(&mut app, Pos2::new(500.0, 200.0), Pos2::new(500.0, 260.0));
        assert_eq!(bends(&app), [Pos2::new(350.0, 100.0)]);
        app.selection = vec![Selection::Node(p), Selection::Node(t)];
        drag(&mut app, Pos2::new(200.0, 200.0), Pos2::new(240.0, 200.0));
        assert_eq!(bends(&app), [Pos2::new(390.0, 100.0)]);
        // The views of the objects have bends of their own.
        crate::views::show(&mut app.net, NetView::Objects);
        assert!(bends(&app).is_empty());
        crate::views::show(&mut app.net, NetView::Net);
        // Dragged back onto the line, it goes.
        app.selection = vec![Selection::Arc(0)];
        drag(&mut app, Pos2::new(390.0, 100.0), Pos2::new(390.0, 230.0));
        assert!(bends(&app).is_empty(), "{:?}", bends(&app));
    }

    #[test]
    fn a_bend_clicked_is_selected_and_the_key_takes_out_only_it() {
        let mut net = Net::new("arc");
        let p = add_place(&mut net, Pos2::new(200.0, 200.0));
        let t = diagram::add_transition(&mut net, Pos2::new(500.0, 200.0));
        diagram::connect(&mut net, p, t, "standard");
        let bends = [Pos2::new(300.0, 100.0), Pos2::new(400.0, 100.0)];
        diagram::set_bends(&mut net, 0, &bends);
        let mut app = App::default();
        app.net = net;
        app.view = View {
            pan: Vec2::ZERO,
            zoom: 1.0,
        };
        let arc = Selection::Arc(0);
        let click = |app: &mut App, at: Pos2| drag(app, at, at);
        // The first click selects the arc with the bend it is on.
        click(&mut app, bends[1]);
        assert_eq!(app.single(), Some(arc));
        assert_eq!(app.selected_bend(), Some((arc, 1)));
        assert_eq!(diagram::bends(&app.net, &app.net.arcs[0]), bends);
        // Elsewhere on the arc: the arc again. Escape: the same.
        click(&mut app, Pos2::new(350.0, 100.0));
        assert_eq!((app.single(), app.selected_bend()), (Some(arc), None));
        click(&mut app, bends[0]);
        press(&mut app, Key::Escape);
        assert_eq!((app.single(), app.selected_bend()), (Some(arc), None));

        click(&mut app, bends[0]);
        press(&mut app, Key::Delete);
        assert_eq!(diagram::bends(&app.net, &app.net.arcs[0]), [bends[1]]);
        assert_eq!((app.single(), app.selected_bend()), (Some(arc), None));
        // With no bend selected, the arc.
        press(&mut app, Key::Delete);
        assert!(app.net.arcs.is_empty());
    }

    #[test]
    fn a_bend_of_a_link_is_selected_too() {
        let (mut app, a, _) = app();
        let points = line(&app, a);
        let middle = points[0].lerp(points[1], 0.5);
        let bend = Pos2::new(middle.x, 40.0);
        drag(&mut app, middle, bend);
        // Just dragged, it is the one selected.
        let link = Selection::Link(a);
        assert_eq!(app.selected_bend(), Some((link, 0)));
        press(&mut app, Key::Escape);
        assert_eq!((app.single(), app.selected_bend()), (Some(link), None));
        let at = line(&app, a)[1];
        drag(&mut app, at, at);
        assert_eq!(app.selected_bend(), Some((link, 0)));
        press(&mut app, Key::Delete);
        assert_eq!(line(&app, a).len(), 2);
        assert_eq!(app.single(), Some(link));
    }

    #[test]
    fn a_shared_place_is_marked_only_where_objects_are_shown() {
        let (mut app, ..) = app();
        for (view, marked) in [
            (NetView::Objects, 1),
            (NetView::Net, 0),
            (NetView::Folded, 1),
        ] {
            crate::views::show(&mut app.net, view);
            assert_eq!(diagram::shared_places(&app.net).len(), marked, "{view:?}");
        }
    }
}
