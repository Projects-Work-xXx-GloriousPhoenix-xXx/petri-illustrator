//! Arcs: their paths, bends and order.

use super::Node;
use super::frames::frames;
use crate::geometry;
use crate::geometry::NodeShape;
use eframe::egui::{Pos2, Vec2};
use petri_core::{Arc, ArcBends, ArcEnds, Direction, Net, ObjectId, PlaceId, TransitionId, View};
use std::collections::HashMap;

/// Spacing between parallel arcs joining the same place and transition.
pub(super) const PARALLEL_SPACING: f32 = 14.0;

/// Share of a node's half-width that parallel arcs may use, so they do not meet it at a corner.
const EDGE_MARGIN: f32 = 0.8;

/// How an arc is drawn: a polyline from the edge of its source to the edge of its target.
#[derive(Debug, Clone)]
pub(crate) struct ArcPath {
    pub(crate) points: Vec<Pos2>,
    /// Unit vector of the arc's direction where it reaches its target.
    pub(crate) end_direction: Vec2,
    /// Unit vector across the line, to the side of its label: of arcs side by side, outwards.
    pub(crate) label_side: Vec2,
    /// Point to put the weight label at.
    pub(crate) label: Pos2,
}

fn source_and_target(arc: &Arc) -> (Node, Node) {
    let place = Node::Place(arc.place);
    let transition = Node::Transition(arc.transition);
    match arc.direction {
        Direction::Input => (place, transition),
        Direction::Output => (transition, place),
    }
}

/// The arcs that copies of counted objects have to places of their own (see
/// [`petri_core::Place::copy_references`]), straight ones, besides those drawn: each with the
/// index of the arc it is a copy of.
pub(crate) fn arcs_of_copies(net: &Net) -> Vec<(usize, Arc)> {
    let mut found = Vec::new();
    for (i, arc) in net.arcs.iter().enumerate() {
        for place in net.other_references(arc.place) {
            let arc = Arc {
                place,
                bends: petri_core::ArcBends::default(),
                ..arc.clone()
            };
            found.push((i, arc));
        }
    }
    found
}

/// Paths of all arcs, by arc index. Straight arcs between the same place and transition are drawn
/// as parallel lines, so that each stays visible and clickable; one with bends or ends chosen has a
/// way of its own, and the others stay where they were beside it.
pub(crate) fn arc_paths(net: &Net) -> Vec<ArcPath> {
    let mut groups: HashMap<(PlaceId, TransitionId), Vec<usize>> = HashMap::new();
    for (i, arc) in net.arcs.iter().enumerate() {
        let ends = ends(net, arc);
        if (!bends(net, arc).is_empty() || ends.chosen()) && !ends.beside {
            continue;
        }
        groups
            .entry((arc.place, arc.transition))
            .or_default()
            .push(i);
    }
    let mut offsets = vec![0.0_f32; net.arcs.len()];
    for (&(place, transition), members) in &groups {
        if members.len() < 2 {
            continue;
        }
        #[allow(clippy::cast_precision_loss)]
        let middle = (members.len() - 1) as f32 / 2.0;
        // The outermost arcs must still hit both nodes: never shift past the narrower one's
        // half-width across the line (a transition bar is narrow when reached end-on).
        let (place, transition) = (Node::Place(place), Node::Transition(transition));
        let normal = (transition.position(net) - place.position(net))
            .normalized()
            .rot90();
        let room = place
            .shape(net)
            .half_extent(normal)
            .min(transition.shape(net).half_extent(normal))
            * EDGE_MARGIN;
        let spacing = PARALLEL_SPACING.min(room / middle);
        for (k, &i) in members.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let offset = (k as f32 - middle) * spacing;
            offsets[i] = offset;
        }
    }

    // Nothing is folded in most views: their frames are not looked for.
    let folded = super::nodes(net).any(|n| n.folded_into(net).is_some());
    let frames = if folded { frames(net) } else { Vec::new() };
    let boxes: HashMap<ObjectId, NodeShape> = (frames.into_iter())
        .filter(|f| f.collapsed)
        .map(|f| {
            let shape = NodeShape::Box {
                center: f.rect.center(),
                half: f.rect.size() / 2.0,
            };
            (f.object, shape)
        })
        .collect();
    // A node inside a collapsed object is reached at the object's box.
    let shape_of = |node: Node| {
        node.folded_into(net)
            .and_then(|o| boxes.get(&o).copied())
            .unwrap_or_else(|| node.shape(net))
    };
    net.arcs
        .iter()
        .zip(offsets)
        .map(|(arc, offset)| {
            let (source, target) = source_and_target(arc);
            let (source, target) = (shape_of(source), shape_of(target));
            if source == target {
                // Both ends inside one collapsed object: not drawn.
                return ArcPath {
                    points: Vec::new(),
                    end_direction: Vec2::X,
                    label_side: Vec2::X.rot90(),
                    label: source.center(),
                };
            }
            let (bends, ends) = (bends(net, arc), ends(net, arc));
            // Shift sideways relative to place → transition, so opposite arcs do not cancel out.
            let place = Node::Place(arc.place).position(net);
            let transition = Node::Transition(arc.transition).position(net);
            let shift = (transition - place).normalized().rot90() * offset;
            if !bends.is_empty() || ends.chosen() {
                let ends = match arc.direction {
                    Direction::Input => [ends.place, ends.transition],
                    Direction::Output => [ends.transition, ends.place],
                };
                return own_path(source, target, shift, &bends, ends);
            }
            path_between(source, target, shift)
        })
        .collect()
}

/// The points `arc` bends at in the view shown. None where an end is in a folded object.
pub(crate) fn bends(net: &Net, arc: &Arc) -> Vec<Pos2> {
    let transition = Node::Transition(arc.transition);
    let folded = |n: Node| n.folded_into(net).is_some();
    if folded(transition) || folded(Node::Place(arc.place)) {
        return Vec::new();
    }
    let from = transition.position(net);
    (arc.bends.get(net.view).iter())
        .map(|b| from + Vec2::new(b[0], b[1]))
        .collect()
}

/// Where the line of `arc` meets its nodes in the view shown, where chosen. Nowhere if an end is in
/// a folded object.
pub(crate) fn ends(net: &Net, arc: &Arc) -> ArcEnds {
    let nodes = [Node::Transition(arc.transition), Node::Place(arc.place)];
    if nodes.iter().any(|n| n.folded_into(net).is_some()) {
        return ArcEnds::default();
    }
    arc.bends.ends(net.view)
}

/// The node at one end of `arc`: its target, or else its source.
pub(crate) fn end_node(arc: &Arc, target: bool) -> Node {
    let (from, to) = source_and_target(arc);
    if target { to } else { from }
}

/// Has the line of arc `index` meet the node at one end of it at the point of its edge nearest to
/// `at`, or where the program chooses if `None`; in the view shown.
pub(crate) fn set_end(net: &mut Net, index: usize, target: bool, at: Option<Pos2>, snap: bool) {
    let Some(arc) = net.arcs.get(index) else {
        return;
    };
    let node = end_node(arc, target);
    let shape = node.shape(net);
    let step = at.map(|at| {
        let edge = shape.edge_at(at);
        let edge = if snap { shape.snap_edge(edge) } else { edge };
        let d = edge - shape.center();
        [d.x, d.y]
    });
    change_way(net, index, |bends, view| {
        let ends = bends.ends_mut(view);
        match node {
            Node::Place(_) => ends.place = step,
            Node::Transition(_) => ends.transition = step,
        }
    });
}

/// Changes the bends or the ends of arc `index`. Where that gives it a way of its own, the arcs
/// beside it stay; without one it is among them again.
fn change_way(net: &mut Net, index: usize, change: impl FnOnce(&mut ArcBends, View)) {
    let view = net.view;
    let nodes = |a: &Arc| (a.place, a.transition);
    let of = nodes(&net.arcs[index]);
    let several = net.arcs.iter().filter(|a| nodes(a) == of).count() > 1;
    let bends = &mut net.arcs[index].bends;
    let before = bends.is_drawn(view);
    change(bends, view);
    let after = bends.is_drawn(view);
    let beside = after
        && if before {
            bends.ends(view).beside
        } else {
            several
        };
    if bends.ends(view).beside != beside {
        bends.ends_mut(view).beside = beside;
    }
}

/// Changes the points arc `index` bends at in the view shown.
pub(crate) fn set_bends(net: &mut Net, index: usize, points: &[Pos2]) {
    let Some(arc) = net.arcs.get(index) else {
        return;
    };
    let from = Node::Transition(arc.transition).position(net);
    let steps = points.iter().map(|&p| p - from).map(|d| [d.x, d.y]);
    let steps: Vec<[f32; 2]> = steps.collect();
    change_way(net, index, |bends, view| *bends.get_mut(view) = steps);
}

/// Adds a bend at `p` to arc `index`, in the part of its line nearest to `p`. Returns its index.
pub(crate) fn add_bend(net: &mut Net, path: &ArcPath, index: usize, p: Pos2) -> Option<usize> {
    let (part, _) = (path.points.windows(2))
        .map(|w| geometry::distance_to_segment(p, w[0], w[1]))
        .enumerate()
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    let mut points = bends(net, net.arcs.get(index)?);
    let part = part.min(points.len());
    points.insert(part, p);
    set_bends(net, index, &points);
    Some(part)
}

/// Drops bend `bend` of arc `index` where it hardly bends the line.
pub(crate) fn tidy_bend(net: &mut Net, index: usize, bend: usize) {
    let paths = arc_paths(net);
    if let Some(path) = paths.get(index)
        && let Some(&[before, at, after]) =
            (path.points.get(bend..bend + 3)).and_then(|w| w.first_chunk())
        && geometry::distance_to_segment(at, before, after) < 4.0
    {
        remove_bend(net, index, bend);
    }
}

pub(crate) fn remove_bend(net: &mut Net, index: usize, bend: usize) {
    let Some(arc) = net.arcs.get(index) else {
        return;
    };
    let mut points = bends(net, arc);
    if bend < points.len() {
        points.remove(bend);
        set_bends(net, index, &points);
    }
}

/// Before `nodes` move by `by`: the bends of an arc whose transition moves without its place stay
/// where they are. Those of an arc moved whole go along.
pub(crate) fn hold_bends(net: &mut Net, nodes: &[Node], by: Vec2) {
    let view = net.view;
    let shown = |net: &Net, p: PlaceId| {
        if view == petri_core::View::Net {
            net.resolve(p)
        } else {
            p
        }
    };
    for i in 0..net.arcs.len() {
        let (place, transition) = (net.arcs[i].place, net.arcs[i].transition);
        if net.arcs[i].bends.get(view).is_empty()
            || !nodes.contains(&Node::Transition(transition))
            || nodes.contains(&Node::Place(shown(net, place)))
        {
            continue;
        }
        for b in net.arcs[i].bends.get_mut(view) {
            *b = [b[0] - by.x, b[1] - by.y];
        }
    }
}

/// A line through `bends` from the edge of the source to the edge of the target: at the points of
/// `ends`, steps from their middles, or where it would go on to the middle, moved sideways by
/// `shift` for one of parallel arcs.
fn own_path(
    source: NodeShape,
    target: NodeShape,
    shift: Vec2,
    bends: &[Pos2],
    ends: [Option<[f32; 2]>; 2],
) -> ArcPath {
    let (a, b) = (source.center() + shift, target.center() + shift);
    let on_edge = |shape: NodeShape, step: Option<[f32; 2]>| {
        step.map(|s| shape.edge_at(shape.center() + Vec2::from(s)))
    };
    let (from, to) = (on_edge(source, ends[0]), on_edge(target, ends[1]));
    let first = bends.first().copied().or(to).unwrap_or(b);
    let start =
        from.unwrap_or_else(|| (source.exit_along(a, (first - a).normalized())).unwrap_or(a));
    let last = bends.last().copied().unwrap_or(from.unwrap_or(a));
    let dir = (to.unwrap_or(b) - last).normalized();
    let end = to.unwrap_or_else(|| target.exit_along(b, -dir).unwrap_or(b));
    let mut points = vec![start];
    points.extend(bends);
    points.push(end);
    let (label, label_direction) = geometry::middle(&points).unwrap_or((start, dir));
    ArcPath {
        points,
        end_direction: dir,
        label_side: label_direction.rot90(),
        label,
    }
}

fn path_between(source: NodeShape, target: NodeShape, shift: Vec2) -> ArcPath {
    // A straight line between the centres, moved sideways by `shift` for parallel arcs,
    // cut where it leaves the source and enters the target.
    let (a, b) = (source.center() + shift, target.center() + shift);
    let dir = (b - a).normalized();
    let start = source.exit_along(a, dir).unwrap_or(a);
    let end = target.exit_along(b, -dir).unwrap_or(b);
    ArcPath {
        points: vec![start, end],
        end_direction: dir,
        label_side: if shift.length() > 0.1 {
            shift.normalized()
        } else {
            dir.rot90()
        },
        label: start.lerp(end, 0.5),
    }
}

/// The arc whose line passes within `tolerance` of `p`.
pub(crate) fn arc_at(arcs: &[Arc], paths: &[ArcPath], p: Pos2, tolerance: f32) -> Option<usize> {
    // Of lines about as near, the one drawn over the others.
    let rank = |d: f32| (d / tolerance * 3.0).floor();
    (arcs.iter().zip(paths))
        .enumerate()
        .map(|(i, (arc, path))| {
            let d = geometry::distance_to_polyline(p, &path.points);
            (i, d, arc.order)
        })
        .filter(|&(_, d, _)| d <= tolerance)
        .min_by(|a, b| {
            (rank(a.1).total_cmp(&rank(b.1)))
                .then(b.2.cmp(&a.2))
                .then(a.1.total_cmp(&b.1))
        })
        .map(|(i, ..)| i)
}

/// The arcs in the order they are drawn in: the later, the more it is over.
pub(crate) fn drawing_order(arcs: &[Arc]) -> Vec<usize> {
    let mut all: Vec<usize> = (0..arcs.len()).collect();
    all.sort_by_key(|&i| arcs[i].order);
    all
}

/// Puts `chosen` over all the other arcs, or under them. Returns whether anything changed.
pub(crate) fn put_over(arcs: &mut [Arc], chosen: &[usize], over: bool) -> bool {
    let others = (arcs.iter().enumerate())
        .filter(|(i, _)| !chosen.contains(i))
        .map(|(_, a)| a.order);
    let edge = if over {
        others.max().map(|o| o.saturating_add(1))
    } else {
        others.min().map(|o| o.saturating_sub(1))
    };
    let Some(edge) = edge else {
        return false;
    };
    let mut changed = false;
    for &i in chosen {
        let order = &mut arcs[i].order;
        // Already there: its number stays.
        let to = if over {
            edge.max(*order)
        } else {
            edge.min(*order)
        };
        changed |= to != *order;
        *order = to;
    }
    changed
}

/// What happened when the user drew an arc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Connect {
    Added(usize),
    /// Output arcs are standard, or of all tokens if the transition takes all of a place; a standard one was added instead of the chosen kind.
    AddedStandardOutput(usize),
    /// The same arc (same ends, direction and kind) already existed: its weight grew by one.
    WeightAdded(usize),
    /// Both ends are places or both are transitions.
    SameKindOfNode,
}

/// Whether an output arc of `t` may put as many tokens as were taken: it takes all tokens of a place.
pub(crate) fn may_put_all(net: &Net, t: TransitionId) -> bool {
    net.inputs(t).any(Arc::is_all)
}

/// Draws an arc from `from` to `to`. Place → transition gives an input arc of `kind`,
/// transition → place an output arc.
pub(crate) fn connect(net: &mut Net, from: Node, to: Node, requested: &str) -> Connect {
    let (place, transition, direction, kind) = match (from, to) {
        (Node::Place(p), Node::Transition(t)) => (p, t, Direction::Input, requested),
        (Node::Transition(t), Node::Place(p)) => (
            p,
            t,
            Direction::Output,
            if requested == petri_core::All::ID && may_put_all(net, t) {
                requested
            } else {
                "standard"
            },
        ),
        _ => return Connect::SameKindOfNode,
    };
    if let Some(existing) = net.arcs.iter().position(|a| {
        a.place == place && a.transition == transition && a.direction == direction && a.kind == kind
    }) {
        // Drawing it again means one more: a negative dynamic-priority weight grows away from 0.
        let weight = net.arcs[existing].only_weight();
        *weight = if *weight < 0 {
            weight.saturating_sub(1)
        } else {
            weight.saturating_add(1)
        };
        return Connect::WeightAdded(existing);
    }
    match direction {
        Direction::Input => net.add_input(place, transition, 1, kind),
        Direction::Output => net.add_output(transition, place, 1),
    }
    let index = net.arcs.len() - 1;
    if kind == requested {
        Connect::Added(index)
    } else {
        Connect::AddedStandardOutput(index)
    }
}

/// Turns an arc around: place → transition becomes transition → place and back. The reversed arc
/// is standard, since only input arcs have other kinds. Returns `false` (and changes nothing) if
/// the same arc already exists the other way.
pub(crate) fn reverse(net: &mut Net, index: usize) -> bool {
    let Some(arc) = net.arcs.get(index) else {
        return false;
    };
    let direction = match arc.direction {
        Direction::Input => Direction::Output,
        Direction::Output => Direction::Input,
    };
    let (place, transition) = (arc.place, arc.transition);
    let duplicate = net.arcs.iter().any(|a| {
        a.place == place
            && a.transition == transition
            && a.direction == direction
            && a.kind == "standard"
    });
    if duplicate {
        return false;
    }
    let arc = &mut net.arcs[index];
    arc.direction = direction;
    arc.bends.reverse();
    arc.kind = "standard".to_owned();
    arc.make_positive();
    true
}
