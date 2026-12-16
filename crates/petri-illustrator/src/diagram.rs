//! The net as a diagram: nodes and arcs with their positions, hit-testing and edits.
//! No drawing and no egui state here, so it can be tested on its own.

use std::collections::HashMap;

use eframe::egui::{Pos2, Vec2};
use petri_core::{Arc, Direction, LabelPosition, Net, PlaceId, TransitionId};

#[cfg(test)]
use crate::geometry::TRANSITION_SIZE;
use crate::geometry::{self, NodeShape};

/// Spacing between parallel arcs joining the same place and transition.
const PARALLEL_SPACING: f32 = 14.0;
/// Share of a node's half-width that parallel arcs may use, so they do not meet it at a corner.
const EDGE_MARGIN: f32 = 0.8;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Node {
    Place(PlaceId),
    Transition(TransitionId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Selection {
    Node(Node),
    Arc(usize),
}

pub(crate) fn place_id(index: usize) -> PlaceId {
    PlaceId(u32::try_from(index).unwrap_or(u32::MAX))
}

pub(crate) fn transition_id(index: usize) -> TransitionId {
    TransitionId(u32::try_from(index).unwrap_or(u32::MAX))
}

fn pos(p: [f32; 2]) -> Pos2 {
    Pos2::new(p[0], p[1])
}

impl Node {
    pub(crate) fn exists(self, net: &Net) -> bool {
        match self {
            Self::Place(id) => (id.0 as usize) < net.places.len(),
            Self::Transition(id) => (id.0 as usize) < net.transitions.len(),
        }
    }

    pub(crate) fn position(self, net: &Net) -> Pos2 {
        match self {
            Self::Place(id) => pos(net.places[id.0 as usize].position),
            Self::Transition(id) => pos(net.transitions[id.0 as usize].position),
        }
    }

    pub(crate) fn set_position(self, net: &mut Net, p: Pos2) {
        let slot = match self {
            Self::Place(id) => &mut net.places[id.0 as usize].position,
            Self::Transition(id) => &mut net.transitions[id.0 as usize].position,
        };
        *slot = [p.x, p.y];
    }

    pub(crate) fn label(self, net: &Net) -> LabelPosition {
        match self {
            Self::Place(id) => net.places[id.0 as usize].label,
            Self::Transition(id) => net.transitions[id.0 as usize].label,
        }
    }

    #[cfg(test)]
    pub(crate) fn set_label(self, net: &mut Net, label: LabelPosition) {
        match self {
            Self::Place(id) => net.places[id.0 as usize].label = label,
            Self::Transition(id) => net.transitions[id.0 as usize].label = label,
        }
    }

    pub(crate) fn shape(self, net: &Net) -> NodeShape {
        match self {
            Self::Place(_) => NodeShape::place(self.position(net)),
            Self::Transition(_) => NodeShape::transition(self.position(net)),
        }
    }

    pub(crate) fn name(self, net: &Net) -> &str {
        match self {
            Self::Place(id) => &net.places[id.0 as usize].name,
            Self::Transition(id) => &net.transitions[id.0 as usize].name,
        }
    }
}

impl Selection {
    /// Whether the selected item still exists (after undo, for example).
    pub(crate) fn exists(self, net: &Net) -> bool {
        match self {
            Self::Node(node) => node.exists(net),
            Self::Arc(index) => index < net.arcs.len(),
        }
    }
}

/// All nodes, places first. Later nodes are drawn on top.
pub(crate) fn nodes(net: &Net) -> impl Iterator<Item = Node> + '_ {
    let places = (0..net.places.len()).map(|i| Node::Place(place_id(i)));
    let transitions = (0..net.transitions.len()).map(|i| Node::Transition(transition_id(i)));
    places.chain(transitions)
}

/// The topmost node at `p`.
pub(crate) fn node_at(net: &Net, p: Pos2, tolerance: f32) -> Option<Node> {
    let all: Vec<Node> = nodes(net).collect();
    all.into_iter()
        .rev()
        .find(|node| node.shape(net).contains(p, tolerance))
}

/// How an arc is drawn: a polyline from the edge of its source to the edge of its target.
#[derive(Debug, Clone)]
pub(crate) struct ArcPath {
    pub(crate) points: Vec<Pos2>,
    /// Unit vector of the arc's direction where it reaches its target.
    pub(crate) end_direction: Vec2,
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

/// Paths of all arcs, by arc index. Arcs between the same place and transition are drawn as
/// parallel straight lines, so that each stays visible and clickable.
pub(crate) fn arc_paths(net: &Net) -> Vec<ArcPath> {
    let mut groups: HashMap<(PlaceId, TransitionId), Vec<usize>> = HashMap::new();
    for (i, arc) in net.arcs.iter().enumerate() {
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

    net.arcs
        .iter()
        .zip(offsets)
        .map(|(arc, offset)| {
            let (source, target) = source_and_target(arc);
            let (source, target) = (source.shape(net), target.shape(net));
            // Shift sideways relative to place → transition, so opposite arcs do not cancel out.
            let place = Node::Place(arc.place).position(net);
            let transition = Node::Transition(arc.transition).position(net);
            let normal = (transition - place).normalized().rot90();
            path_between(source, target, normal * offset)
        })
        .collect()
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
        label: start.lerp(end, 0.5),
    }
}

/// The arc whose line passes within `tolerance` of `p`.
pub(crate) fn arc_at(paths: &[ArcPath], p: Pos2, tolerance: f32) -> Option<usize> {
    paths
        .iter()
        .enumerate()
        .map(|(i, path)| (i, geometry::distance_to_polyline(p, &path.points)))
        .filter(|&(_, d)| d <= tolerance)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The first name `prefix1`, `prefix2`, … not used by any of `names`.
pub(crate) fn unique_name<'a>(
    prefix: &str,
    names: impl Iterator<Item = &'a str> + Clone,
) -> String {
    (1..)
        .map(|n| format!("{prefix}{n}"))
        .find(|candidate| !names.clone().any(|name| name == candidate))
        .unwrap_or_else(|| prefix.to_owned())
}

pub(crate) fn add_place(net: &mut Net, at: Pos2) -> Node {
    let name = unique_name("P", net.places.iter().map(|p| p.name.as_str()));
    let node = Node::Place(net.add_place(name, 0));
    node.set_position(net, at);
    node
}

pub(crate) fn add_transition(net: &mut Net, at: Pos2) -> Node {
    let name = unique_name("T", net.transitions.iter().map(|t| t.name.as_str()));
    let node = Node::Transition(net.add_transition(name, 0));
    node.set_position(net, at);
    node
}

/// What happened when the user drew an arc.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Connect {
    Added(usize),
    /// Output arcs are always standard; a standard one was added instead of the chosen kind.
    AddedStandardOutput(usize),
    /// The same arc already exists.
    Exists(usize),
    /// Both ends are places or both are transitions.
    SameKindOfNode,
}

/// Draws an arc from `from` to `to`. Place → transition gives an input arc of `kind`,
/// transition → place an output arc.
pub(crate) fn connect(net: &mut Net, from: Node, to: Node, requested: &str) -> Connect {
    let (place, transition, direction, kind) = match (from, to) {
        (Node::Place(p), Node::Transition(t)) => (p, t, Direction::Input, requested),
        (Node::Transition(t), Node::Place(p)) => (p, t, Direction::Output, "standard"),
        _ => return Connect::SameKindOfNode,
    };
    if let Some(existing) = net.arcs.iter().position(|a| {
        a.place == place && a.transition == transition && a.direction == direction && a.kind == kind
    }) {
        return Connect::Exists(existing);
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

/// Removes the selected node (with its arcs) or arc.
pub(crate) fn delete(net: &mut Net, selection: Selection) {
    // Errors only mean the item is already gone, which is the wanted result.
    match selection {
        Selection::Node(Node::Place(id)) => {
            let _ = net.remove_place(id);
        }
        Selection::Node(Node::Transition(id)) => {
            let _ = net.remove_transition(id);
        }
        Selection::Arc(index) => {
            if index < net.arcs.len() {
                net.arcs.remove(index);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn two_nodes() -> (Net, Node, Node) {
        let mut net = Net::new("n");
        let p = add_place(&mut net, Pos2::new(0.0, 0.0));
        let t = add_transition(&mut net, Pos2::new(100.0, 0.0));
        (net, p, t)
    }

    #[test]
    fn new_nodes_get_free_names() {
        let (mut net, p, _) = two_nodes();
        add_place(&mut net, Pos2::ZERO);
        delete(&mut net, Selection::Node(p));
        let third = add_place(&mut net, Pos2::ZERO);
        // P1 was deleted, P2 still exists, so the new place takes P1 again.
        assert_eq!(third.name(&net), "P1");
    }

    #[test]
    fn connecting_decides_direction_and_refuses_bad_arcs() {
        let (mut net, p, t) = two_nodes();
        assert_eq!(connect(&mut net, p, t, "inhibitor"), Connect::Added(0));
        assert_eq!(net.arcs[0].direction, Direction::Input);
        assert_eq!(net.arcs[0].kind, "inhibitor");

        assert_eq!(
            connect(&mut net, t, p, "inhibitor"),
            Connect::AddedStandardOutput(1)
        );
        assert_eq!(net.arcs[1].direction, Direction::Output);
        assert_eq!(net.arcs[1].kind, "standard");

        assert_eq!(connect(&mut net, p, t, "inhibitor"), Connect::Exists(0));
        assert_eq!(connect(&mut net, p, p, "standard"), Connect::SameKindOfNode);
    }

    #[test]
    fn hit_testing_nodes_and_arcs() {
        let (mut net, p, t) = two_nodes();
        connect(&mut net, p, t, "standard");
        assert_eq!(node_at(&net, Pos2::new(3.0, 3.0), 0.0), Some(p));
        assert_eq!(node_at(&net, Pos2::new(100.0, 15.0), 0.0), Some(t));
        assert_eq!(node_at(&net, Pos2::new(50.0, 0.0), 0.0), None);

        let paths = arc_paths(&net);
        assert_eq!(arc_at(&paths, Pos2::new(50.0, 2.0), 4.0), Some(0));
        assert_eq!(arc_at(&paths, Pos2::new(50.0, 30.0), 4.0), None);
    }

    #[test]
    fn opposite_arcs_are_parallel_lines() {
        let (mut net, p, t) = two_nodes();
        connect(&mut net, p, t, "standard");
        connect(&mut net, t, p, "standard");
        let paths = arc_paths(&net);
        let mid = |i: usize| paths[i].label;
        assert!(mid(0).distance(mid(1)) > PARALLEL_SPACING * 0.9);
        // Each arc still ends at its target's edge.
        let end_of_input = *paths[0].points.last().unwrap();
        assert!(t.shape(&net).contains(end_of_input, 0.5));
    }

    #[test]
    fn parallel_arcs_reaching_a_transition_end_on_still_hit_it() {
        let mut net = Net::new("n");
        let p = add_place(&mut net, Pos2::new(0.0, 200.0));
        let t = add_transition(&mut net, Pos2::new(0.0, 0.0));
        connect(&mut net, p, t, "standard");
        connect(&mut net, t, p, "standard");
        let paths = arc_paths(&net);
        for path in &paths {
            let (first, last) = (path.points[0], *path.points.last().unwrap());
            for end in [first, last] {
                let on_place = p.shape(&net).contains(end, 0.5);
                let on_transition = t.shape(&net).contains(end, 0.5);
                assert!(
                    on_place || on_transition,
                    "arc end {end:?} is on neither node"
                );
            }
            // The end at the transition is on its bottom edge, not inside the bar.
            let at_transition = if t.shape(&net).contains(first, 0.5) {
                first
            } else {
                last
            };
            assert!((at_transition.y - TRANSITION_SIZE.y / 2.0).abs() < 1e-3);
        }
        assert!(paths[0].label.distance(paths[1].label) > 4.0);
    }

    #[test]
    fn deleting_a_node_removes_its_arcs() {
        let (mut net, p, t) = two_nodes();
        connect(&mut net, p, t, "standard");
        delete(&mut net, Selection::Node(t));
        assert!(net.arcs.is_empty());
        assert!(!Selection::Node(t).exists(&net));
    }
}
