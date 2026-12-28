//! The lines of links between Petri objects: which places they join, where they leave the boxes
//! of folded objects (their ports) and the points they bend at. Pure functions, in diagram units.

mod crossings;
mod editing;
mod labels;
mod ports;

#[cfg(test)]
mod tests;

use crate::diagram::{Frame, Node, PORT_RADIUS};
use crate::geometry::PLACE_RADIUS;
use crate::{diagram, geometry};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, ObjectId, PlaceId, PortSpot, Side, View};
use ports::{
    BoxSide, End, Row, box_ends, clear_spot, face, name_ports, outward, reach, side_facing, spot_at,
};
use std::collections::HashMap;

pub(crate) use crossings::{
    Crossing, Hopped, MARK_SIZE, MARK_SIZES, SAME_POINT, UsualCrossings, crossing_hint,
    crossing_name, crossings_of, hopping, styled_crossings, tracks, usual_crossing,
};
pub(crate) use editing::{
    Edges, drag, edges_at, move_bends, remove_bend, reset_size, resize, straighten, tidy_bend,
};
pub(crate) use labels::{LABEL_GAP, SMALL_SIZE, box_size, name_center};

/// A place of a collapsed object that is linked to a place outside it, on the edge of the box. A
/// place has a port for every side its lines leave on, and every spot chosen for one.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Port {
    pub(crate) object: ObjectId,
    pub(crate) place: PlaceId,
    /// The place's name; with its object's when another port of the box has the same name.
    pub(crate) label: String,
    pub(crate) at: Pos2,
    /// Out of the box, across its edge.
    pub(crate) outward: Vec2,
}

impl Port {
    /// Where on `rect`, the box of its object, it is.
    pub(crate) fn spot(&self, rect: Rect) -> PortSpot {
        let side = [Side::Left, Side::Right, Side::Top, Side::Bottom]
            .into_iter()
            .find(|&s| outward(s) == self.outward)
            .unwrap_or(Side::Left);
        PortSpot {
            side,
            along: across(side, self.at) - across(side, rect.center()),
        }
    }
}

/// The line of a reference place's link.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Line {
    pub(crate) reference: PlaceId,
    /// The place at its other end.
    pub(crate) to: PlaceId,
    /// From the reference's end to the other.
    pub(crate) points: Vec<Pos2>,
    /// Whether it goes to a place that only some copies of the object use: a straight line the
    /// program draws, with nothing in it to drag.
    pub(crate) of_copies: bool,
}

/// A part of a line that can be dragged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Handle {
    /// Its end at the reference place.
    From,
    /// Its other end.
    To,
    /// The bend with this index.
    Bend(usize),
}

#[derive(Debug, Clone, Default)]
pub(crate) struct Drawing {
    pub(crate) ports: Vec<Port>,
    /// The ports if those moved by hand (see `Route::beside`) were where the program had them: a
    /// box keeps the size these give it.
    pub(crate) unmoved: Vec<Port>,
    pub(crate) lines: Vec<Line>,
}

/// The lines with a drawing between two things: (the reference, the place its line goes to).
fn drawn(net: &Net) -> Vec<(PlaceId, PlaceId)> {
    diagram::links(net)
        .filter(|&(a, b)| {
            let (oa, ob) = (
                Node::Place(a).folded_into(net),
                Node::Place(b).folded_into(net),
            );
            oa.is_none() || oa != ob
        })
        .collect()
}

fn pos(p: [f32; 2]) -> Pos2 {
    Pos2::new(p[0], p[1])
}

/// The ports of the collapsed objects among `frames`, and the lines of all links.
pub(crate) fn drawing(net: &Net, frames: &[Frame]) -> Drawing {
    // In the view of the net a reference lies under its place.
    if net.view == View::Net {
        return Drawing::default();
    }
    let boxes: HashMap<ObjectId, Rect> = frames
        .iter()
        .filter(|f| f.collapsed)
        .map(|f| (f.object, f.rect))
        .collect();
    let mut drawn = drawn(net);
    // Then the lines to the places only some copies use.
    let usual = drawn.len();
    for p in (0..net.places.len()).map(diagram::place_id) {
        let from = Node::Place(p).folded_into(net);
        for to in net.other_references(p) {
            if from.is_none() || from != Node::Place(to).folded_into(net) {
                drawn.push((p, to));
            }
        }
    }
    let ends = box_ends(net, &drawn, usual, &boxes);

    // The ports: those with a chosen spot, then the others spread along the side they face.
    let mut ports: Vec<Port> = Vec::new();
    let mut port_of: HashMap<(usize, PlaceId), Pos2> = HashMap::new();
    let mut taken: HashMap<BoxSide, Vec<f32>> = HashMap::new();
    let mut free: HashMap<BoxSide, Vec<(PlaceId, Vec<&End>)>> = HashMap::new();
    let mut unmoved: Vec<Port> = Vec::new();
    let add = |ports: &mut Vec<Port>, object: ObjectId, place: PlaceId, side: Side, at: Pos2| {
        if !ports.iter().any(|p| p.place == place && p.at == at) {
            ports.push(Port {
                object,
                place,
                label: net.place_name(place).to_owned(),
                at,
                outward: outward(side),
            });
        }
    };
    for end in &ends {
        let rect = boxes[&end.object];
        if let Some(spot) = end.spot {
            let at = spot_at(rect, spot);
            add(&mut ports, end.object, end.place, spot.side, at);
            port_of.insert((end.line, end.place), at);
            if !end.beside {
                add(&mut unmoved, end.object, end.place, spot.side, at);
                let reach = reach(rect, spot.side);
                taken
                    .entry((end.object, spot.side))
                    .or_default()
                    .push(spot.along.clamp(-reach, reach));
            }
        }
        // One moved by hand keeps its place among the others, empty.
        if end.spot.is_none() || end.beside {
            let places = free
                .entry((end.object, side_facing(rect, end.toward)))
                .or_default();
            match places.iter_mut().find(|(p, _)| *p == end.place) {
                Some((_, ends)) => ends.push(end),
                None => places.push((end.place, vec![end])),
            }
        }
    }
    let mut rows: Vec<Row> = (free.into_iter())
        .map(|((object, side), places)| Row::new(net, object, side, boxes[&object], places))
        .collect();
    rows.sort_by_key(|r| (r.object.0, r.side as u8));
    face(&mut rows, &drawn, &ends, &boxes);
    for row in rows {
        let (object, side) = (row.object, row.side);
        let rect = boxes[&object];
        let used = taken.entry((object, side)).or_default();
        let reach = reach(rect, side);
        for ((place, mut ends), at) in row.places.into_iter().zip(row.at) {
            ends.retain(|e| e.spot.is_none());
            if ends.is_empty() {
                add(
                    &mut unmoved,
                    object,
                    place,
                    side,
                    spot_at(
                        rect,
                        PortSpot {
                            side,
                            along: at - across(side, rect.center()),
                        },
                    ),
                );
                continue;
            }
            let along = clear_spot(at - across(side, rect.center()), reach, used);
            used.push(along);
            let at = spot_at(rect, PortSpot { side, along });
            add(&mut ports, object, place, side, at);
            add(&mut unmoved, object, place, side, at);
            for end in ends {
                port_of.insert((end.line, place), at);
            }
        }
    }
    ports.sort_by(|a, b| {
        (a.place.0.cmp(&b.place.0))
            .then(a.at.x.total_cmp(&b.at.x))
            .then(a.at.y.total_cmp(&b.at.y))
    });
    name_ports(net, &mut ports);
    name_ports(net, &mut unmoved);

    let lines = drawn
        .iter()
        .enumerate()
        .map(|(i, &(a, b))| {
            // Each end's middle, and the space to leave round it.
            let end = |p: PlaceId| match port_of.get(&(i, p)) {
                Some(&at) => (at, PORT_RADIUS + 2.0),
                None => (Node::Place(p).position(net), PLACE_RADIUS + 3.0),
            };
            let ((from, from_gap), (to, to_gap)) = (end(a), end(b));
            let mut points = vec![from];
            if i < usual {
                let bends = &net.places[a.0 as usize].line.route(net.view).bends;
                points.extend(bends.iter().copied().map(pos));
                if bends.is_empty()
                    && let Some(way) = diagram::rings::way_round(net, frames, a)
                {
                    points.extend(way);
                }
            }
            points.push(to);
            let last = points.len() - 1;
            points[0] = from + (points[1] - from).normalized() * from_gap;
            points[last] = to + (points[last - 1] - to).normalized() * to_gap;
            Line {
                reference: a,
                to: b,
                points,
                of_copies: i >= usual,
            }
        })
        .collect();
    Drawing {
        ports,
        unmoved,
        lines,
    }
}

/// The coordinate of `p` that changes along `side`.
fn across(side: Side, p: Pos2) -> f32 {
    match side {
        Side::Left | Side::Right => p.y,
        Side::Top | Side::Bottom => p.x,
    }
}

impl Drawing {
    /// The line passing within `tolerance` of `p`, of those `shown`.
    pub(crate) fn line_at(
        &self,
        p: Pos2,
        tolerance: f32,
        shown: impl Fn(&Line) -> bool,
    ) -> Option<PlaceId> {
        self.lines
            .iter()
            .filter(|l| shown(l))
            .map(|l| (l.reference, geometry::distance_to_polyline(p, &l.points)))
            .filter(|&(_, d)| d <= tolerance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(r, _)| r)
    }

    pub(crate) fn port_at(&self, p: Pos2, tolerance: f32) -> Option<PlaceId> {
        self.ports
            .iter()
            .filter(|port| port.at.distance(p) <= PORT_RADIUS + tolerance)
            .min_by(|a, b| a.at.distance_sq(p).total_cmp(&b.at.distance_sq(p)))
            .map(|port| port.place)
    }

    /// The ends of the lines at the port under `p`.
    pub(crate) fn ends_at_port(&self, p: Pos2, tolerance: f32) -> Vec<(PlaceId, Handle)> {
        let Some(port) = (self.ports.iter())
            .filter(|port| port.at.distance(p) <= PORT_RADIUS + tolerance)
            .min_by(|a, b| a.at.distance_sq(p).total_cmp(&b.at.distance_sq(p)))
        else {
            return Vec::new();
        };
        let here = |end: Pos2| end.distance(port.at) <= PORT_RADIUS + 3.0;
        (self.lines.iter())
            .filter(|l| !l.of_copies)
            .filter_map(|l| {
                let (&first, &last) = (l.points.first()?, l.points.last()?);
                if l.reference == port.place && here(first) {
                    Some((l.reference, Handle::From))
                } else if l.to == port.place && here(last) {
                    Some((l.reference, Handle::To))
                } else {
                    None
                }
            })
            .collect()
    }

    pub(crate) fn line(&self, reference: PlaceId) -> Option<&Line> {
        self.lines.iter().find(|l| l.reference == reference)
    }

    /// The handle of `reference`'s line within `tolerance` of `p`.
    pub(crate) fn handle_at(&self, reference: PlaceId, p: Pos2, tolerance: f32) -> Option<Handle> {
        let points = &self.line(reference)?.points;
        (0..points.len())
            .map(|i| (i, points[i].distance(p)))
            .filter(|&(_, d)| d <= tolerance)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| match i {
                0 => Handle::From,
                i if i + 1 == points.len() => Handle::To,
                i => Handle::Bend(i - 1),
            })
    }

    /// Adds a bend at `p` to `reference`'s line, in its part nearest to `p`.
    pub(crate) fn bend(&self, net: &mut Net, reference: PlaceId, p: Pos2) -> Option<Handle> {
        let points = &self.line(reference)?.points;
        let (part, _) = points
            .windows(2)
            .map(|w| geometry::distance_to_segment(p, w[0], w[1]))
            .enumerate()
            .min_by(|a, b| a.1.total_cmp(&b.1))?;
        let view = net.view;
        let bends = &mut net.places[reference.0 as usize].line.route_mut(view).bends;
        if bends.is_empty() {
            // A way of its own round the frame stays as it was, with the new bend.
            let way = &points[1..points.len() - 1];
            bends.extend(way.iter().map(|p| [p.x, p.y]));
        }
        bends.insert(part.min(bends.len()), [p.x, p.y]);
        Some(Handle::Bend(part))
    }
}
