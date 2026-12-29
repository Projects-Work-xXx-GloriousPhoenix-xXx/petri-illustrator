//! What the mouse has hold of: arcs, their bends, links and edges of boxes.

use super::{Drag, SNAP};
use crate::app::App;
use crate::diagram::{ArcPath, Frame, Node, Selection};
use crate::i18n::{tr, trf};
use crate::links::{Drawing, Handle};
use crate::{diagram, geometry};
use eframe::egui::Pos2;
use petri_core::PlaceId;

impl App {
    /// Unselects the bend selected, its line staying selected. Returns whether there was one.
    pub(super) fn leave_bend(&mut self) -> bool {
        let selected = self.selected_bend().is_some();
        self.bend = None;
        selected
    }

    /// The bend of the line selected within `tolerance` of `p`.
    pub(super) fn selected_bend_at(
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
    pub(super) fn bend_at(&self, arc: usize, p: Pos2, tolerance: f32) -> Option<usize> {
        diagram::bends(&self.net, self.net.arcs.get(arc)?)
            .iter()
            .position(|b| b.distance(p) <= tolerance)
    }

    /// Which end of the selected arc is within `tolerance` of `p`: whether that at its target.
    pub(super) fn end_at(
        &self,
        paths: &[ArcPath],
        p: Pos2,
        tolerance: f32,
    ) -> Option<(usize, bool)> {
        let Some(Selection::Arc(arc)) = self.single() else {
            return None;
        };
        let points = &paths.get(arc)?.points;
        [(points.first()?, false), (points.last()?, true)]
            .into_iter()
            .map(|(end, target)| (end.distance(p), target))
            .filter(|&(d, _)| d <= tolerance)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, target)| (arc, target))
    }

    /// The drag that starts at `p` on an arc: of a bend or an end of the selected one, or of a
    /// new bend of the arc under it, which gets selected.
    pub(super) fn grab_arc(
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
        if let Some((arc, target)) = self.end_at(paths, p, tolerance) {
            return Some(Drag::End { arc, target });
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
    pub(super) fn grab_edge(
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
    pub(super) fn grab_link(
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
    pub(super) fn drop_link(&mut self, p: Pos2, tolerance: f32) {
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
}
