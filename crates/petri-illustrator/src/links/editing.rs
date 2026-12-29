//! Moving, bending and straightening links, and resizing boxes.

use super::ports::{clear_spot, nearest_spot, reach};
use super::{Handle, drawing, drawn};
use crate::diagram::{FRAME_GRID, Frame, Node};
use crate::{diagram, geometry};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, ObjectId, PlaceId, PortSpot, Side, View};

/// Moves a handle of `reference`'s line to `p`: a bend anywhere, an end along the edge of the box
/// it is on. An end at a place stays there.
pub(crate) fn drag(net: &mut Net, frames: &[Frame], reference: PlaceId, handle: Handle, p: Pos2) {
    let view = net.view;
    let spot = |net: &Net, place: PlaceId| {
        let object = Node::Place(place).folded_into(net)?;
        let frame = frames.iter().find(|f| f.object == object && f.collapsed)?;
        let spot = nearest_spot(frame.rect, p);
        // Clear of the ports of other places: these stay where they are.
        let used: Vec<f32> = (drawing(net, frames).ports.iter())
            .filter(|port| port.object == object && port.place != place)
            .map(|port| port.spot(frame.rect))
            .filter(|other| other.side == spot.side)
            .map(|other| other.along)
            .collect();
        let along = clear_spot(spot.along, reach(frame.rect, spot.side), &used);
        Some(PortSpot { along, ..spot })
    };
    match handle {
        Handle::Bend(i) => {
            let route = net.places[reference.0 as usize].line.route_mut(view);
            if let Some(bend) = route.bends.get_mut(i) {
                *bend = [p.x, p.y];
            }
        }
        Handle::From => {
            if let Some(spot) = spot(net, reference) {
                let route = net.places[reference.0 as usize].line.route_mut(view);
                route.beside[0] |= route.from.is_none();
                route.from = Some(spot);
            }
        }
        Handle::To => {
            if let Some(spot) = net.link_end(reference).and_then(|to| spot(net, to)) {
                let route = net.places[reference.0 as usize].line.route_mut(view);
                route.beside[1] |= route.to.is_none();
                route.to = Some(spot);
            }
        }
    }
}

/// Which edges of a box a drag moves: to the side (-1 left, 1 right) and down (-1 top, 1 bottom).
pub(crate) type Edges = [i8; 2];

/// The edges of `rect` at `p`: one, or two at a corner.
pub(crate) fn edges_at(rect: Rect, p: Pos2, tolerance: f32) -> Option<Edges> {
    if !rect.expand(tolerance).contains(p) {
        return None;
    }
    let near = |min: f32, max: f32, x: f32| {
        if (x - max).abs() <= tolerance {
            1
        } else {
            -i8::from((x - min).abs() <= tolerance)
        }
    };
    let edges = [
        near(rect.min.x, rect.max.x, p.x),
        near(rect.min.y, rect.max.y, p.y),
    ];
    (edges != [0, 0]).then_some(edges)
}

/// Moves `edges` of the box of `object` to `p`; the others, and the ports with a chosen spot, stay
/// where they are. The box gets no smaller than its ports and names need; at that size it is the
/// program's to choose again.
pub(crate) fn resize(net: &mut Net, object: ObjectId, edges: Edges, p: Pos2) {
    let i = object.0 as usize;
    let area = |net: &Net| {
        (diagram::frames(net).iter())
            .find(|f| f.object == object && f.collapsed)
            .map(|f| f.rect)
    };
    let Some(before) = area(net) else {
        return;
    };
    let p = geometry::snap(p, FRAME_GRID);
    let mut size = before.size();
    for axis in 0..2 {
        match edges[axis] {
            1 => size[axis] = p[axis] - before.min[axis],
            -1 => size[axis] = before.max[axis] - p[axis],
            _ => {}
        }
    }
    let old = net.objects[i].folded_size.take();
    let Some(least) = area(net).map(|r| r.size()) else {
        net.objects[i].folded_size = old;
        return;
    };
    let size = size.max(least);
    if size != least {
        net.objects[i].folded_size = Some(size.into());
    }
    let Some(after) = area(net) else {
        return;
    };
    let mut corner = before.min;
    for axis in 0..2 {
        if edges[axis] == -1 {
            corner[axis] = before.max[axis] - after.size()[axis];
        }
    }
    keep_corner(net, object, before, after, corner);
}

/// Gives the size of the box of `object` back to the program; its top left corner stays.
pub(crate) fn reset_size(net: &mut Net, object: ObjectId) {
    let area = |net: &Net| {
        (diagram::frames(net).iter())
            .find(|f| f.object == object && f.collapsed)
            .map(|f| f.rect)
    };
    let before = area(net);
    net.objects[object.0 as usize].folded_size = None;
    if let (Some(before), Some(after)) = (before, area(net)) {
        keep_corner(net, object, before, after, before.min);
    }
}

/// After the box of `object` changed from `before` to `after`: moves it to have its top left corner
/// at `corner`, and its ports with a chosen spot back to where they were.
fn keep_corner(net: &mut Net, object: ObjectId, before: Rect, after: Rect, corner: Pos2) {
    let shift = |net: &mut Net, by: Vec2| {
        for n in diagram::nodes_within(net, object) {
            let at = n.position(net) + by;
            n.set_position(net, at);
        }
    };
    let by = corner - after.min;
    if by != Vec2::ZERO {
        shift(net, by);
        // Halves of the grid round away from zero, so past it a box may land a square off: then
        // its middle goes just off the half.
        let now = (diagram::frames(net).iter())
            .find(|f| f.object == object && f.collapsed)
            .map_or(corner, |f| f.rect.min);
        let off = corner - now;
        if off != Vec2::ZERO {
            shift(
                net,
                Vec2::new(off.x.clamp(-1.0, 1.0), off.y.clamp(-1.0, 1.0)),
            );
        }
    }
    let moved = after.center() + by - before.center();
    if moved == Vec2::ZERO {
        return;
    }
    let view = net.view;
    let back = |spot: &mut Option<PortSpot>| {
        if let Some(spot) = spot {
            spot.along -= match spot.side {
                Side::Left | Side::Right => moved.y,
                Side::Top | Side::Bottom => moved.x,
            };
        }
    };
    for k in 0..net.places.len() {
        let reference = diagram::place_id(k);
        let Some(to) = net.link_end(reference) else {
            continue;
        };
        let here = |p: PlaceId| Node::Place(p).folded_into(net) == Some(object);
        let (from, to) = (here(reference), here(to));
        let route = net.places[k].line.route_mut(view);
        if from {
            back(&mut route.from);
        }
        if to {
            back(&mut route.to);
        }
    }
}

/// Drops the bend with index `i` where it hardly bends the line.
pub(crate) fn tidy_bend(net: &mut Net, frames: &[Frame], reference: PlaceId, i: usize) {
    let points = match drawing(net, frames).line(reference) {
        Some(line) => line.points.clone(),
        None => return,
    };
    if let Some(&[before, at, after]) = points.get(i..i + 3).and_then(|w| w.first_chunk())
        && geometry::distance_to_segment(at, before, after) < 4.0
    {
        remove_bend(net, reference, i);
    }
}

pub(crate) fn remove_bend(net: &mut Net, reference: PlaceId, i: usize) {
    let view = net.view;
    let bends = &mut net.places[reference.0 as usize].line.route_mut(view).bends;
    if i < bends.len() {
        bends.remove(i);
    }
}

/// Moves the bends of the lines between `nodes` along with them.
pub(crate) fn move_bends(net: &mut Net, nodes: &[Node], by: Vec2) {
    if by == Vec2::ZERO {
        return;
    }
    let view = net.view;
    for (a, b) in drawn(net) {
        if nodes.contains(&Node::Place(a)) && nodes.contains(&Node::Place(b)) {
            for p in &mut net.places[a.0 as usize].line.route_mut(view).bends {
                *p = [p[0] + by.x, p[1] + by.y];
            }
        }
    }
}

/// Forgets the bends of the lines that end at one of `nodes`, which were laid out anew.
pub(crate) fn straighten(net: &mut Net, nodes: &[Node]) {
    let view = net.view;
    if view == View::Net {
        return;
    }
    let ends: Vec<(PlaceId, PlaceId)> = diagram::links(net).collect();
    for (a, b) in ends {
        if nodes.contains(&Node::Place(a)) || nodes.contains(&Node::Place(b)) {
            net.places[a.0 as usize].line.route_mut(view).bends.clear();
        }
    }
}
