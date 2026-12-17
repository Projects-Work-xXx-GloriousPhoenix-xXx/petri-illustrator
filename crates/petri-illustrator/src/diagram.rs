//! The net as a diagram: nodes and arcs with their positions, hit-testing and edits.
//! No drawing and no egui state here, so it can be tested on its own.

use std::collections::HashMap;

use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Arc, Direction, LabelPosition, Net, ObjectId, PlaceId, TransitionId};

#[cfg(test)]
use crate::geometry::TRANSITION_SIZE;
use crate::geometry::{self, NodeShape};

/// Spacing between parallel arcs joining the same place and transition.
const PARALLEL_SPACING: f32 = 14.0;
/// Share of a node's half-width that parallel arcs may use, so they do not meet it at a corner.
const EDGE_MARGIN: f32 = 0.8;
/// Space between an object's frame and the nodes in it, room for their labels.
const FRAME_PADDING: f32 = 34.0;
/// Height of the band above a frame that holds the object's name.
pub(crate) const FRAME_TITLE: f32 = 22.0;
/// Size of a collapsed object's box.
pub(crate) const COLLAPSED_SIZE: Vec2 = Vec2::new(150.0, 60.0);
/// Marks a reference, in a copied fragment, to a place that was not copied: the rest is the
/// place's id in the net it was copied from.
const OUTSIDE: u32 = 1 << 31;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Node {
    Place(PlaceId),
    Transition(TransitionId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Selection {
    Node(Node),
    Arc(usize),
    Object(ObjectId),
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

    /// The object the node belongs to.
    pub(crate) fn object(self, net: &Net) -> Option<ObjectId> {
        match self {
            Self::Place(id) => net.places[id.0 as usize].object,
            Self::Transition(id) => net.transitions[id.0 as usize].object,
        }
    }

    pub(crate) fn set_object(self, net: &mut Net, object: Option<ObjectId>) {
        match self {
            Self::Place(id) => net.places[id.0 as usize].object = object,
            Self::Transition(id) => net.transitions[id.0 as usize].object = object,
        }
    }

    /// False inside a collapsed object.
    pub(crate) fn visible(self, net: &Net) -> bool {
        self.object(net)
            .and_then(|o| net.objects.get(o.0 as usize))
            .is_none_or(|o| !o.collapsed)
    }

    pub(crate) fn shape(self, net: &Net) -> NodeShape {
        match self {
            Self::Place(_) => NodeShape::place(self.position(net)),
            Self::Transition(id) => NodeShape::transition_with(
                self.position(net),
                net.transitions[id.0 as usize].orientation,
            ),
        }
    }

    /// Its name; a reference place has the name of the place it stands for.
    pub(crate) fn name(self, net: &Net) -> &str {
        match self {
            Self::Place(id) => net.place_name(id),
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
            Self::Object(id) => (id.0 as usize) < net.objects.len(),
        }
    }
}

/// All nodes, places first. Later nodes are drawn on top.
pub(crate) fn nodes(net: &Net) -> impl Iterator<Item = Node> + '_ {
    let places = (0..net.places.len()).map(|i| Node::Place(place_id(i)));
    let transitions = (0..net.transitions.len()).map(|i| Node::Transition(transition_id(i)));
    places.chain(transitions)
}

/// The topmost visible node at `p`.
pub(crate) fn node_at(net: &Net, p: Pos2, tolerance: f32) -> Option<Node> {
    let all: Vec<Node> = nodes(net).collect();
    all.into_iter()
        .rev()
        .find(|node| node.visible(net) && node.shape(net).contains(p, tolerance))
}

/// The nodes of object `o`.
pub(crate) fn members(net: &Net, o: ObjectId) -> Vec<Node> {
    nodes(net).filter(|n| n.object(net) == Some(o)).collect()
}

/// The nodes of the selection, with the nodes of selected objects.
pub(crate) fn selected_nodes(net: &Net, items: &[Selection]) -> Vec<Node> {
    let mut out = Vec::new();
    for item in items {
        let add: Vec<Node> = match *item {
            Selection::Node(n) => vec![n],
            Selection::Object(o) => members(net, o),
            Selection::Arc(_) => Vec::new(),
        };
        for n in add {
            if n.exists(net) && !out.contains(&n) {
                out.push(n);
            }
        }
    }
    out
}

/// How an object is drawn: a frame around its nodes, or a box if it is collapsed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    pub(crate) object: ObjectId,
    /// Around the nodes, or the collapsed box.
    pub(crate) rect: Rect,
    /// The band with the name: above the frame, or the whole collapsed box.
    pub(crate) title: Rect,
    pub(crate) collapsed: bool,
}

/// The box around the nodes of object `o`, without padding.
fn member_bounds(net: &Net, o: ObjectId) -> Option<Rect> {
    let mut bounds = Rect::NOTHING;
    for node in members(net, o) {
        bounds = bounds.union(node.shape(net).bounds());
    }
    // An empty object has no frame.
    bounds.is_finite().then_some(bounds)
}

/// Frames of the objects that have nodes, in object order (later ones on top).
pub(crate) fn frames(net: &Net) -> Vec<Frame> {
    (0..net.objects.len())
        .filter_map(|i| {
            let object = ObjectId(u32::try_from(i).unwrap_or(u32::MAX));
            let bounds = member_bounds(net, object)?;
            let collapsed = net.objects[i].collapsed;
            let (rect, title) = if collapsed {
                let rect = Rect::from_center_size(bounds.center(), COLLAPSED_SIZE);
                (rect, rect)
            } else {
                let rect = bounds.expand(FRAME_PADDING);
                let title = Rect::from_min_max(
                    Pos2::new(rect.min.x, rect.min.y - FRAME_TITLE),
                    Pos2::new(rect.max.x, rect.min.y),
                );
                (rect, title)
            };
            Some(Frame {
                object,
                rect,
                title,
                collapsed,
            })
        })
        .collect()
}

/// The object whose name band (or collapsed box) is at `p`; the topmost one.
pub(crate) fn object_at(frames: &[Frame], p: Pos2) -> Option<ObjectId> {
    frames
        .iter()
        .rev()
        .find(|f| f.title.contains(p))
        .map(|f| f.object)
}

/// Puts `nodes` into a new object and returns it.
pub(crate) fn make_object(net: &mut Net, nodes: &[Node]) -> ObjectId {
    let name = unique_name("Object", net.objects.iter().map(|o| o.name.as_str()));
    let object = net.add_object(name, 0);
    for &node in nodes {
        node.set_object(net, Some(object));
    }
    object
}

/// Adds a reference place for `place` to object `object`, at the right of the object's nodes
/// (or next to the place when outside objects). Returns it.
pub(crate) fn add_reference(net: &mut Net, place: PlaceId, object: Option<ObjectId>) -> PlaceId {
    let place = net.resolve(place);
    let near = match object.and_then(|o| member_bounds(net, o)) {
        Some(bounds) => Pos2::new(bounds.max.x + 60.0, bounds.center().y),
        None => Node::Place(place).position(net) + Vec2::new(60.0, 60.0),
    };
    let name = net.places[place.0 as usize].name.clone();
    let reference = net.add_place(name, 0);
    let r = &mut net.places[reference.0 as usize];
    r.reference = Some(place);
    r.object = object;
    let at = geometry::snap(near, 10.0);
    r.position = [at.x, at.y];
    reference
}

/// What drawing a line from one place to another did. Places are linked through reference
/// places, not arcs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Link {
    /// `reference` now stands for `place`.
    Linked { reference: PlaceId, place: PlaceId },
    /// Neither is a reference place: nothing changed.
    BothReal,
    /// The same place, or a reference to it already.
    Already,
}

/// Links two places by making the reference place among them stand for the other one (for
/// the other's place, if both are references).
pub(crate) fn link(net: &mut Net, from: PlaceId, to: PlaceId) -> Link {
    let is_reference = |p: PlaceId| net.places[p.0 as usize].reference.is_some();
    let (reference, target) = match (is_reference(from), is_reference(to)) {
        (false, false) => return Link::BothReal,
        (true, _) => (from, net.resolve(to)),
        (false, true) => (to, from),
    };
    if reference == target || net.resolve(reference) == target {
        return Link::Already;
    }
    net.places[reference.0 as usize].reference = Some(target);
    Link::Linked {
        reference,
        place: target,
    }
}

/// Copies object `o` with its nodes and the arcs between them, moved by `offset`, as a new
/// object named like it with the next free number. References to places of other objects stay
/// references to the same places. Returns the new object.
pub(crate) fn duplicate_object(net: &mut Net, o: ObjectId, offset: Vec2) -> Option<ObjectId> {
    let object = net.objects.get(o.0 as usize)?.clone();
    let items: Vec<Selection> = members(net, o).into_iter().map(Selection::Node).collect();
    let fragment = extract(net, &items);
    let added = merge(net, &fragment, offset);
    let name = free_name(&object.name, net.objects.iter().map(|o| o.name.as_str()));
    let copy = net.add_object(name, object.priority);
    for item in added {
        if let Selection::Node(node) = item {
            node.set_object(net, Some(copy));
        }
    }
    Some(copy)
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

    let boxes: HashMap<ObjectId, NodeShape> = frames(net)
        .into_iter()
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
        node.object(net)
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
                    label: source.center(),
                };
            }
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
    /// The same arc (same ends, direction and kind) already existed: its weight grew by one.
    WeightAdded(usize),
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
        // Drawing it again means one more: a negative dynamic-priority weight grows away from 0.
        let weight = &mut net.arcs[existing].weight;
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
    arc.kind = "standard".to_owned();
    arc.weight = arc.weight.saturating_abs().max(1);
    true
}

/// Removes all `items`: arcs, and nodes with their arcs.
pub(crate) fn delete_all(net: &mut Net, items: &[Selection]) {
    let mut arcs = Vec::new();
    let mut places = Vec::new();
    let mut transitions = Vec::new();
    let mut objects = Vec::new();
    for node in selected_nodes(net, items) {
        match node {
            Node::Place(id) => places.push(id),
            Node::Transition(id) => transitions.push(id),
        }
    }
    for item in items {
        match *item {
            Selection::Arc(i) => arcs.push(i),
            Selection::Object(o) => objects.push(o),
            Selection::Node(_) => {}
        }
    }
    // Highest index first, so that removing one does not shift the ones still to remove.
    arcs.sort_unstable();
    arcs.dedup();
    for i in arcs.into_iter().rev() {
        if i < net.arcs.len() {
            net.arcs.remove(i);
        }
    }
    // Removed together: removing one place may remove reference places with lower ids.
    net.remove_places(&places);
    transitions.sort_unstable();
    transitions.dedup();
    for id in transitions.into_iter().rev() {
        // An error only means it is already gone.
        let _ = net.remove_transition(id);
    }
    objects.sort_unstable();
    objects.dedup();
    for id in objects.into_iter().rev() {
        let _ = net.remove_object(id);
    }
}

/// Nodes touching `rect`, and the arcs whose both ends are among them.
pub(crate) fn select_in_rect(net: &Net, rect: Rect) -> Vec<Selection> {
    let inside: Vec<Node> = nodes(net)
        .filter(|n| n.visible(net) && n.shape(net).hits_rect(rect))
        .collect();
    let mut items: Vec<Selection> = inside.iter().copied().map(Selection::Node).collect();
    for (i, arc) in net.arcs.iter().enumerate() {
        if inside.contains(&Node::Place(arc.place))
            && inside.contains(&Node::Transition(arc.transition))
        {
            items.push(Selection::Arc(i));
        }
    }
    items
}

/// Every node and arc.
pub(crate) fn select_all(net: &Net) -> Vec<Selection> {
    nodes(net)
        .map(Selection::Node)
        .chain((0..net.arcs.len()).map(Selection::Arc))
        .collect()
}

/// The selected nodes and the arcs between them, as a net of their own (for copying).
pub(crate) fn extract(net: &Net, items: &[Selection]) -> Net {
    let mut fragment = Net::new(net.name.clone());
    // Object ids stay as they are; pasting keeps them where the object has the same name.
    fragment.objects.clone_from(&net.objects);
    let mut places = HashMap::new();
    let mut transitions = HashMap::new();
    let chosen = selected_nodes(net, items);
    for node in nodes(net) {
        if !chosen.contains(&node) {
            continue;
        }
        match node {
            Node::Place(id) => {
                fragment.places.push(net.places[id.0 as usize].clone());
                places.insert(id, place_id(fragment.places.len() - 1));
            }
            Node::Transition(id) => {
                fragment
                    .transitions
                    .push(net.transitions[id.0 as usize].clone());
                transitions.insert(id, transition_id(fragment.transitions.len() - 1));
            }
        }
    }
    for arc in &net.arcs {
        if let (Some(&place), Some(&transition)) =
            (places.get(&arc.place), transitions.get(&arc.transition))
        {
            fragment.arcs.push(Arc {
                place,
                transition,
                ..arc.clone()
            });
        }
    }
    for place in &mut fragment.places {
        if let Some(target) = place.reference {
            place.reference = Some(
                places
                    .get(&target)
                    .copied()
                    .unwrap_or(PlaceId(OUTSIDE | target.0)),
            );
        }
    }
    fragment
}

/// Centre of the box around all nodes, if there are any.
pub(crate) fn center(net: &Net) -> Option<Pos2> {
    bounds(net).map(|b| b.center())
}

/// The box around the centres of all nodes, if there are any.
pub(crate) fn bounds(net: &Net) -> Option<Rect> {
    let mut bounds = Rect::NOTHING;
    for node in nodes(net) {
        bounds.extend_with(node.position(net));
    }
    bounds.is_finite().then_some(bounds)
}

/// `name`, or if it is taken, the first free name with the same prefix (`P3` → `P4`, …).
fn free_name<'a>(name: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    if !taken.clone().any(|t| t == name) {
        return name.to_owned();
    }
    let prefix = name.trim_end_matches(|c: char| c.is_ascii_digit());
    unique_name(if prefix.is_empty() { "N" } else { prefix }, taken)
}

/// Adds `fragment` to `net`, moved by `offset`. Taken names get the next free number. Returns
/// the added nodes and arcs, to select them.
pub(crate) fn merge(net: &mut Net, fragment: &Net, offset: Vec2) -> Vec<Selection> {
    let shifted = |p: [f32; 2]| [p[0] + offset.x, p[1] + offset.y];
    let (place_base, transition_base) = (net.places.len(), net.transitions.len());
    // An object of the fragment is kept if this net has one of the same name at the same id.
    let object = |o: Option<ObjectId>, net: &Net| {
        o.filter(|o| {
            let theirs = fragment.objects.get(o.0 as usize).map(|x| &x.name);
            let ours = net.objects.get(o.0 as usize).map(|x| &x.name);
            theirs.is_some() && theirs == ours
        })
    };
    let mut added = Vec::new();
    for place in &fragment.places {
        let reference = place.reference.and_then(|r| {
            if r.0 & OUTSIDE == 0 {
                Some(place_id(place_base + r.0 as usize))
            } else {
                // A place outside the copy: still there if this is the net it came from.
                let outside = PlaceId(r.0 & !OUTSIDE);
                net.places
                    .get(outside.0 as usize)
                    .is_some_and(|p| p.reference.is_none() && p.name == place.name)
                    .then_some(outside)
            }
        });
        let name = if reference.is_some() {
            place.name.clone()
        } else {
            free_name(&place.name, net.places.iter().map(|p| p.name.as_str()))
        };
        let object = object(place.object, net);
        net.places.push(petri_core::Place {
            name,
            position: shifted(place.position),
            reference,
            object,
            ..place.clone()
        });
        added.push(Selection::Node(Node::Place(place_id(net.places.len() - 1))));
    }
    for transition in &fragment.transitions {
        let name = free_name(
            &transition.name,
            net.transitions.iter().map(|t| t.name.as_str()),
        );
        let object = object(transition.object, net);
        net.transitions.push(petri_core::Transition {
            name,
            position: shifted(transition.position),
            object,
            ..transition.clone()
        });
        added.push(Selection::Node(Node::Transition(transition_id(
            net.transitions.len() - 1,
        ))));
    }
    for arc in &fragment.arcs {
        let (p, t) = (arc.place.0 as usize, arc.transition.0 as usize);
        if p >= fragment.places.len() || t >= fragment.transitions.len() {
            continue;
        }
        net.arcs.push(Arc {
            place: place_id(place_base + p),
            transition: transition_id(transition_base + t),
            ..arc.clone()
        });
        added.push(Selection::Arc(net.arcs.len() - 1));
    }
    added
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
        delete_all(&mut net, &[Selection::Node(p)]);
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

        assert_eq!(
            connect(&mut net, p, t, "inhibitor"),
            Connect::WeightAdded(0)
        );
        assert_eq!(
            connect(&mut net, p, t, "inhibitor"),
            Connect::WeightAdded(0)
        );
        assert_eq!(net.arcs[0].weight, 3);
        assert_eq!(connect(&mut net, t, p, "standard"), Connect::WeightAdded(1));
        assert_eq!(net.arcs[1].weight, 2);
        // Another kind between the same nodes is a separate arc.
        assert_eq!(connect(&mut net, p, t, "standard"), Connect::Added(2));
        net.arcs[2].kind = "dynamic-priority".to_owned();
        net.arcs[2].weight = -1;
        assert_eq!(
            connect(&mut net, p, t, "dynamic-priority"),
            Connect::WeightAdded(2)
        );
        assert_eq!(net.arcs[2].weight, -2);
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
    fn reversing_an_arc() {
        let (mut net, p, t) = two_nodes();
        connect(&mut net, p, t, "inhibitor");
        assert!(reverse(&mut net, 0));
        assert_eq!(net.arcs[0].direction, Direction::Output);
        assert_eq!(net.arcs[0].kind, "standard");
        assert!(reverse(&mut net, 0));
        assert_eq!(net.arcs[0].direction, Direction::Input);

        // Refuses to create a duplicate of an existing arc.
        connect(&mut net, t, p, "standard");
        assert!(!reverse(&mut net, 0));
        assert_eq!(net.arcs[0].direction, Direction::Input);
    }

    #[test]
    fn deleting_several_items_at_once() {
        let mut net = Net::new("n");
        let p1 = add_place(&mut net, Pos2::ZERO);
        let p2 = add_place(&mut net, Pos2::new(0.0, 100.0));
        let p3 = add_place(&mut net, Pos2::new(0.0, 200.0));
        let t = add_transition(&mut net, Pos2::new(100.0, 0.0));
        connect(&mut net, p1, t, "standard");
        connect(&mut net, t, p3, "standard");
        connect(&mut net, p2, t, "inhibitor");
        // P1, P3 and the inhibitor arc: only P2 and T are left, with no arcs.
        delete_all(
            &mut net,
            &[Selection::Node(p3), Selection::Arc(2), Selection::Node(p1)],
        );
        assert_eq!(net.places.len(), 1);
        assert_eq!(net.places[0].name, "P2");
        assert!(net.arcs.is_empty());
    }

    #[test]
    fn box_selection_takes_nodes_and_arcs_between_them() {
        let (mut net, p, t) = two_nodes();
        connect(&mut net, p, t, "standard");
        let far = add_place(&mut net, Pos2::new(500.0, 500.0));
        let items = select_in_rect(
            &net,
            Rect::from_min_max(Pos2::new(-30.0, -30.0), Pos2::new(130.0, 30.0)),
        );
        assert!(items.contains(&Selection::Node(p)));
        assert!(items.contains(&Selection::Node(t)));
        assert!(items.contains(&Selection::Arc(0)));
        assert!(!items.contains(&Selection::Node(far)));
    }

    #[test]
    fn copy_and_paste_renames_and_keeps_arcs() {
        let (mut net, p, t) = two_nodes();
        connect(&mut net, p, t, "inhibitor");
        let fragment = extract(&net, &[Selection::Node(p), Selection::Node(t)]);
        assert_eq!(fragment.arcs.len(), 1);

        let added = merge(&mut net, &fragment, Vec2::new(0.0, 100.0));
        assert_eq!(added.len(), 3);
        assert_eq!(net.places[1].name, "P2");
        assert_eq!(net.transitions[1].name, "T2");
        assert_eq!(net.places[1].position, [0.0, 100.0]);
        let copy = &net.arcs[1];
        assert_eq!(
            (copy.place, copy.transition),
            (place_id(1), transition_id(1))
        );
        assert_eq!(copy.kind, "inhibitor");
        net.validate(&petri_core::ArcKindRegistry::with_builtins())
            .unwrap();
    }

    #[test]
    fn copying_leaves_out_arcs_to_unselected_nodes() {
        let (mut net, p, t) = two_nodes();
        connect(&mut net, p, t, "standard");
        let fragment = extract(&net, &[Selection::Node(p)]);
        assert_eq!(fragment.places.len(), 1);
        assert!(fragment.arcs.is_empty());
    }

    #[test]
    fn deleting_a_node_removes_its_arcs() {
        let (mut net, p, t) = two_nodes();
        connect(&mut net, p, t, "standard");
        delete_all(&mut net, &[Selection::Node(t)]);
        assert!(net.arcs.is_empty());
        assert!(!Selection::Node(t).exists(&net));
    }

    /// A source object with a queue, and a server object using it through a reference.
    fn shop() -> (Net, ObjectId, ObjectId, PlaceId, PlaceId) {
        let mut net = Net::new("shop");
        let queue = add_place(&mut net, Pos2::new(0.0, 0.0));
        let make = add_transition(&mut net, Pos2::new(-60.0, 0.0));
        let source = make_object(&mut net, &[queue, make]);
        let Node::Place(queue) = queue else {
            unreachable!()
        };
        let serve = add_transition(&mut net, Pos2::new(300.0, 0.0));
        let server = make_object(&mut net, &[serve]);
        let reference = add_reference(&mut net, queue, Some(server));
        connect(&mut net, Node::Place(reference), serve, "standard");
        (net, source, server, queue, reference)
    }

    #[test]
    fn objects_get_frames_and_free_names() {
        let (net, source, server, ..) = shop();
        assert_eq!(net.objects[source.0 as usize].name, "Object1");
        assert_eq!(net.objects[server.0 as usize].name, "Object2");
        let frames = frames(&net);
        assert_eq!(frames.len(), 2);
        let title = frames[0].title.center();
        assert_eq!(object_at(&frames, title), Some(source));
        assert_eq!(object_at(&frames, frames[0].rect.center()), None);
    }

    #[test]
    fn a_reference_is_placed_in_its_object_and_named_after_its_place() {
        let (net, _, server, queue, reference) = shop();
        let r = &net.places[reference.0 as usize];
        assert_eq!((r.reference, r.object), (Some(queue), Some(server)));
        assert!(r.position[0] > 300.0);
        assert_eq!(Node::Place(reference).name(&net), "P1");
    }

    #[test]
    fn duplicating_an_object_keeps_references_to_other_objects() {
        let (mut net, _, server, queue, _) = shop();
        let copy = duplicate_object(&mut net, server, Vec2::new(0.0, 200.0)).unwrap();
        assert_eq!(net.objects[copy.0 as usize].name, "Object3");
        let members = members(&net, copy);
        assert_eq!(members.len(), 2);
        let copied_reference = members
            .iter()
            .find_map(|n| match n {
                Node::Place(p) => Some(*p),
                Node::Transition(_) => None,
            })
            .unwrap();
        assert_eq!(
            net.places[copied_reference.0 as usize].reference,
            Some(queue)
        );
        assert_eq!(net.arcs.len(), 2);
        net.validate(&petri_core::ArcKindRegistry::with_builtins())
            .unwrap();
    }

    #[test]
    fn deleting_an_object_deletes_its_nodes_and_the_references_to_them() {
        let (mut net, source, server, ..) = shop();
        delete_all(&mut net, &[Selection::Object(source)]);
        assert_eq!(net.objects.len(), 1);
        assert_eq!(net.objects[0].name, "Object2");
        // The queue, its maker and the reference to the queue are gone; the server stays.
        assert!(net.places.is_empty());
        assert_eq!(net.transitions.len(), 1);
        assert_eq!(net.transitions[0].object, Some(ObjectId(0)));
        assert!(net.arcs.is_empty());
        let _ = server;
    }

    #[test]
    fn a_folded_object_hides_its_nodes_and_inner_arcs() {
        let (mut net, _, server, ..) = shop();
        net.objects[server.0 as usize].collapsed = true;
        let serve = Node::Transition(transition_id(1));
        assert!(!serve.visible(&net));
        assert_eq!(node_at(&net, serve.position(&net), 1.0), None);
        // The arc from the reference to the transition is inside the folded object.
        assert!(arc_paths(&net)[0].points.is_empty());
    }

    #[test]
    fn a_line_between_places_links_the_reference_among_them() {
        let mut net = Net::new("links");
        let Node::Place(a) = add_place(&mut net, Pos2::ZERO) else {
            unreachable!()
        };
        let Node::Place(b) = add_place(&mut net, Pos2::ZERO) else {
            unreachable!()
        };
        assert_eq!(link(&mut net, a, b), Link::BothReal);
        let r = add_reference(&mut net, a, None);
        assert_eq!(link(&mut net, r, a), Link::Already);
        assert_eq!(
            link(&mut net, b, r),
            Link::Linked {
                reference: r,
                place: b
            }
        );
        assert_eq!(net.resolve(r), b);
        // From a reference to another reference: to the place that one stands for.
        let s = add_reference(&mut net, a, None);
        assert_eq!(
            link(&mut net, s, r),
            Link::Linked {
                reference: s,
                place: b
            }
        );
    }
}
