//! The canvas under the mouse.

use super::{Drag, SNAP, Transform};
use crate::app::{App, Mode, Tool};
use crate::diagram::{Node, Selection};
use crate::i18n::trf;
use crate::links::Handle;
use crate::{diagram, geometry};
use eframe::egui;
use eframe::egui::{PointerButton, Pos2, Rect, Vec2};
use petri_core::TransitionId;

impl App {
    pub(super) fn pointer(
        &mut self,
        ui: &egui::Ui,
        response: &egui::Response,
        tf: Transform,
        tolerance: f32,
    ) {
        // What is under the pointer matters only when a button goes down or up: in a large net it
        // is not looked for in every frame.
        let acts = response.clicked()
            || response.double_clicked()
            || response.secondary_clicked()
            || response.drag_started()
            || response.drag_stopped();
        let (paths, frames, links) = if acts || matches!(self.drag, Some(Drag::Link)) {
            let frames = diagram::frames(&self.net);
            let links = crate::links::drawing(&self.net, &frames);
            (diagram::arc_paths(&self.net), frames, links)
        } else {
            Default::default()
        };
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

        // Ctrl (Cmd on a Mac) adds to the selection.
        let adding = ui.input(|i| i.modifiers.command);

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
            self.link_drag = if self.mode == Mode::Edit && self.tool == Tool::Select && !adding {
                self.grab_link(&links, start, tolerance, at)
            } else {
                Vec::new()
            };
            let bend = if self.mode == Mode::Edit
                && self.tool == Tool::Select
                && !adding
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
                        if adding {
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
                    adding,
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
            Some(Drag::End { arc, target }) => {
                if let Some(p) = response.interact_pointer_pos() {
                    let free = ui.input(|i| i.modifiers.alt);
                    diagram::set_end(&mut self.net, arc, target, Some(tf.to_diagram(p)), !free);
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

        // A double click on an end of the selected arc leaves it to the program again.
        if response.double_clicked()
            && self.mode == Mode::Edit
            && let Some(p) = response.interact_pointer_pos()
            && let Some((arc, target)) = self.end_at(&paths, tf.to_diagram(p), tolerance)
        {
            diagram::set_end(&mut self.net, arc, target, None, false);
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
            let bend = (self.mode == Mode::Edit && self.tool == Tool::Select && !adding)
                .then(|| self.selected_bend_at(&links, tf.to_diagram(p), tolerance))
                .flatten();
            self.bend = bend;
            self.crossing = None;
            if bend.is_some() {
                return;
            }
            // So do its ends: the first click of a double one leaves it selected.
            if self.mode == Mode::Edit
                && self.tool == Tool::Select
                && !adding
                && (self.end_at(&paths, tf.to_diagram(p), tolerance)).is_some()
            {
                return;
            }
            if self.mode == Mode::Edit
                && self.tool == Tool::Select
                && !adding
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
                    self.edit_click(at, spot, adding);
                    // Clicked at a bend, a line is selected with it.
                    if self.tool == Tool::Select && !adding {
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

    fn edit_click(&mut self, at: Option<Selection>, spot: Pos2, adding: bool) {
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
            (_, Some(item)) if adding => self.toggle(item),
            (_, None) if adding => {}
            _ => self.select(at),
        }
    }

    fn try_fire(&mut self, t: TransitionId) {
        if self.enabled().contains(&t) {
            self.fire(t);
        } else {
            let name = self.net.transitions[t.0 as usize].name.clone();
            self.info(trf!("{name} is not enabled.", name));
        }
    }
}
