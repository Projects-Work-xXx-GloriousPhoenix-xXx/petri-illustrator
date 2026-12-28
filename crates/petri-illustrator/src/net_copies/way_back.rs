//! The lines from the last copy of a ring back to the first where they lie in one row.

use eframe::egui::{Pos2, Vec2};
use petri_core::{Direction, Net, ObjectId};

use super::Origins;
use crate::diagram::{self, Node};
use crate::geometry::PLACE_RADIUS;

/// From the lowest node to the first line under it: room for texts.
const UNDER: f32 = 100.0;
/// Between the lines.
const LANE: f32 = 20.0;
/// From the outer nodes to a line that goes round them.
const BESIDE: f32 = 60.0;

/// The bends of the arcs of `net`, drawn from `model`, that lead from the last copy of a ring back
/// to the first, by their indices: down, under the row, and up again. As steps from the
/// transition, from the source on.
pub(super) fn ways_back(model: &Net, net: &Net, from: &Origins) -> Vec<(usize, Vec<[f32; 2]>)> {
    let mut found = Vec::new();
    if !from.sampled {
        return found;
    }
    for (i, object) in model.objects.iter().enumerate() {
        let id = ObjectId(u32::try_from(i).unwrap_or(u32::MAX));
        let count = object.count as usize;
        if count < 5
            || model.counted_around(object.parent).is_some()
            || model.ring_places(id).next().is_none()
        {
            continue;
        }
        let nodes = |copy: Option<usize>| {
            let places = (from.places.iter().zip(&net.places))
                .filter(move |(o, _)| {
                    copy.is_none_or(|c| o.copy == c)
                        && model.counted_around(model.places[o.index].object) == Some(id)
                })
                .map(|(_, p)| Pos2::from(p.position));
            let transitions = (from.transitions.iter().zip(&net.transitions))
                .filter(move |(o, _)| {
                    copy.is_none_or(|c| o.copy == c)
                        && model.counted_around(model.transitions[o.index].object) == Some(id)
                })
                .map(|(_, t)| Pos2::from(t.position));
            places.chain(transitions)
        };
        let bottom = nodes(None).map(|p| p.y).fold(f32::NEG_INFINITY, f32::max);
        let right = nodes(Some(count - 1))
            .map(|p| p.x)
            .fold(f32::NEG_INFINITY, f32::max);
        let left = nodes(Some(0)).map(|p| p.x).fold(f32::INFINITY, f32::min);
        // Down from a node, unless another one is in the way.
        let free = |at: Pos2| {
            diagram::nodes(net).all(|n| {
                let p: Pos2 = n.position(net);
                p.y <= at.y + 1.0 || p.y > bottom || (p.x - at.x).abs() > PLACE_RADIUS + 10.0
            })
        };
        let mut lines: Vec<(usize, Pos2, Pos2)> = (net.arcs.iter().enumerate())
            .filter(|(i, arc)| {
                let (o, place) = (from.arcs[*i], from.places[arc.place.0 as usize]);
                o.copy == count - 1
                    && !place.single()
                    && place.copy == 0
                    && model.counted_around(model.places[place.index].object) == Some(id)
                    && model.next_copy_of(model.arcs[o.index].place).is_some()
            })
            .map(|(i, arc)| {
                let t = Node::Transition(arc.transition).position(net);
                (i, t, Node::Place(arc.place).position(net))
            })
            .collect();
        // Those that go straight down lie inside, the lower and the more to the left first.
        lines.sort_by(|(_, a, _), (_, b, _)| (free(*b).cmp(&free(*a))).then(a.x.total_cmp(&b.x)));
        let mut beside = [0.0, 0.0];
        let mut entered: Vec<Pos2> = Vec::new();
        for (lane, (i, t, p)) in lines.into_iter().enumerate() {
            let y = bottom + UNDER + LANE * lane as f32;
            let mut way = Vec::new();
            if free(t) {
                way.push(Pos2::new(t.x, y));
            } else {
                let x = right + BESIDE + beside[0];
                beside[0] += LANE;
                way.extend([Pos2::new(x, t.y), Pos2::new(x, y)]);
            }
            if free(p) && !entered.contains(&p) {
                way.push(Pos2::new(p.x, y));
                entered.push(p);
            } else {
                let x = left - BESIDE - beside[1];
                beside[1] += LANE;
                way.extend([Pos2::new(x, y), Pos2::new(x, p.y)]);
            }
            if net.arcs[i].direction == Direction::Input {
                way.reverse();
            }
            let steps = way.into_iter().map(|p| <[f32; 2]>::from(p - t));
            found.push((i, steps.collect()));
        }
    }
    found
}

/// Where the line from the middle of a box of half size `half` leaves it towards `to`.
pub(crate) fn edge(middle: Pos2, half: Vec2, to: Pos2) -> Pos2 {
    let d = to - middle;
    let k = (half.x / d.x.abs()).min(half.y / d.y.abs());
    middle + d * k.min(1.0)
}
