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
/// Least space between an object's frame and the nodes in it, room for their labels.
const FRAME_PADDING: f32 = 30.0;
/// Frames and boxes of objects lie on the lines of the canvas's grid, this far apart.
pub(crate) const FRAME_GRID: f32 = 20.0;
/// Height of the band above a frame that holds the object's name.
pub(crate) const FRAME_TITLE: f32 = 20.0;
/// Size of a collapsed object's box: a whole number of grid squares.
pub(crate) const COLLAPSED_SIZE: Vec2 = Vec2::new(160.0, 60.0);
/// The most a collapsed object's box can be stretched to.
const MOST_SIZE: f32 = 4000.0;
/// Radius of a port on a collapsed object's box.
pub(crate) const PORT_RADIUS: f32 = 5.0;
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
    /// The line of the link of this reference place.
    Link(PlaceId),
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

    /// Where its name is drawn in the view shown.
    pub(crate) fn label(self, net: &Net) -> LabelPosition {
        let (label, layouts) = match self {
            Self::Place(id) => {
                let p = &net.places[id.0 as usize];
                (p.label, &p.layouts)
            }
            Self::Transition(id) => {
                let t = &net.transitions[id.0 as usize];
                (t.label, &t.layouts)
            }
        };
        match (net.view, layouts.net_label) {
            (petri_core::View::Net, Some(own)) => own,
            _ => label,
        }
    }

    /// Sets where its name is drawn in the view shown: that of the net has its own, the views of
    /// the objects share one.
    pub(crate) fn set_label(self, net: &mut Net, label: LabelPosition) {
        let view = net.view;
        let (shared, layouts) = match self {
            Self::Place(id) => {
                let p = &mut net.places[id.0 as usize];
                (&mut p.label, &mut p.layouts)
            }
            Self::Transition(id) => {
                let t = &mut net.transitions[id.0 as usize];
                (&mut t.label, &mut t.layouts)
            }
        };
        if view == petri_core::View::Net {
            layouts.net_label = (label != *shared).then_some(label);
        } else {
            *shared = label;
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

    /// False inside a collapsed object, or inside an object inside one; in the view of the net,
    /// false for a reference place (it lies under the place it stands for).
    pub(crate) fn visible(self, net: &Net) -> bool {
        if net.view == petri_core::View::Net {
            return !matches!(self, Self::Place(id) if net.places[id.0 as usize].reference.is_some());
        }
        self.folded_into(net).is_none()
    }

    /// The collapsed object whose box it is drawn as: the outermost collapsed one around it.
    pub(crate) fn folded_into(self, net: &Net) -> Option<ObjectId> {
        folded(net, self.object(net)?)
    }

    pub(crate) fn shape(self, net: &Net) -> NodeShape {
        match self {
            Self::Place(_) => NodeShape::place(self.position(net)),
            Self::Transition(id) => NodeShape::transition_with(
                self.position(net),
                net.transitions[id.0 as usize].turn(net.view),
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
            Self::Link(p) => net.link_end(p).is_some(),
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

/// The nodes of object `o`, without those of the objects inside it.
pub(crate) fn members(net: &Net, o: ObjectId) -> Vec<Node> {
    nodes(net).filter(|n| n.object(net) == Some(o)).collect()
}

/// The nodes of object `o` and of the objects inside it, at any depth.
pub(crate) fn nodes_within(net: &Net, o: ObjectId) -> Vec<Node> {
    nodes(net)
        .filter(|n| n.object(net).is_some_and(|m| net.within(m, o)))
        .collect()
}

/// The outermost collapsed object among `o` and the objects around it. The view of the net has
/// no objects to fold.
pub(crate) fn folded(net: &Net, o: ObjectId) -> Option<ObjectId> {
    if net.view == petri_core::View::Net {
        return None;
    }
    std::iter::once(o)
        .chain(net.ancestors(o))
        .rfind(|x| net.objects.get(x.0 as usize).is_some_and(|x| x.collapsed))
}

/// The nodes of the selection, with the nodes of selected objects.
pub(crate) fn selected_nodes(net: &Net, items: &[Selection]) -> Vec<Node> {
    let mut out = Vec::new();
    for item in items {
        let add: Vec<Node> = match *item {
            Selection::Node(n) => vec![n],
            Selection::Object(o) => nodes_within(net, o),
            Selection::Arc(_) | Selection::Link(_) => Vec::new(),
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

/// Frames of the objects that have nodes, outer ones first (later ones on top). An object's
/// frame holds the frames of the objects inside it; nothing inside a collapsed object has one.
/// The view of the net has none.
pub(crate) fn frames(net: &Net) -> Vec<Frame> {
    if net.view == petri_core::View::Net {
        return Vec::new();
    }
    let frames = frames_with(net, &HashMap::new());
    if frames.iter().all(|f| !f.collapsed) {
        return frames;
    }
    // Then the boxes with room for their ports.
    let ports = crate::links::drawing(net, &frames).ports;
    let sizes = (frames.iter().filter(|f| f.collapsed))
        .map(|f| {
            let least = crate::links::box_size(net, f.object, &ports);
            // Not past what a drawing holds, whatever a file says.
            let chosen = (net.objects[f.object.0 as usize].folded_size)
                .filter(|s| s.iter().all(|x| x.is_finite()))
                .map_or(Vec2::ZERO, |[w, h]| {
                    (Vec2::new(w, h).min(Vec2::splat(MOST_SIZE)) / FRAME_GRID).round() * FRAME_GRID
                });
            (f.object, least.max(chosen))
        })
        .collect();
    frames_with(net, &sizes)
}

/// The frames, with boxes of these `sizes`.
fn frames_with(net: &Net, sizes: &HashMap<ObjectId, Vec2>) -> Vec<Frame> {
    let id = |i: usize| ObjectId(u32::try_from(i).unwrap_or(u32::MAX));
    let depth: Vec<usize> = (0..net.objects.len())
        .map(|i| net.ancestors(id(i)).len())
        .collect();
    // Inner objects first: an object's frame goes round theirs.
    let mut order: Vec<usize> = (0..net.objects.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(depth[i]));
    let mut made: HashMap<ObjectId, Frame> = HashMap::new();
    for i in order {
        let object = id(i);
        let mut bounds = member_bounds(net, object).unwrap_or(Rect::NOTHING);
        for child in net.children(Some(object)) {
            if let Some(f) = made.get(&child) {
                bounds = bounds.union(f.rect.union(f.title));
            }
        }
        // An empty object has no frame.
        if !bounds.is_finite() {
            continue;
        }
        let collapsed = net.objects[i].collapsed;
        let (rect, title) = if collapsed {
            let size = sizes.get(&object).copied().unwrap_or(COLLAPSED_SIZE);
            // Where a box of the least size lies, grown evenly both ways: boxes in a line stay in
            // it. An odd grid square goes to the right or down.
            let min = (bounds.center() - COLLAPSED_SIZE / 2.0) / FRAME_GRID;
            let grown = ((size - COLLAPSED_SIZE) / (2.0 * FRAME_GRID)).floor();
            let min = Pos2::new(min.x.round() - grown.x, min.y.round() - grown.y) * FRAME_GRID;
            let rect = Rect::from_min_size(min, size);
            (rect, rect)
        } else {
            // Out to the next lines of the grid.
            let rect = bounds.expand(FRAME_PADDING);
            let rect = Rect::from_min_max(
                (rect.min / FRAME_GRID).floor() * FRAME_GRID,
                (rect.max / FRAME_GRID).ceil() * FRAME_GRID,
            );
            let title = Rect::from_min_max(
                Pos2::new(rect.min.x, rect.min.y - FRAME_TITLE),
                Pos2::new(rect.max.x, rect.min.y),
            );
            (rect, title)
        };
        made.insert(
            object,
            Frame {
                object,
                rect,
                title,
                collapsed,
            },
        );
    }
    let mut frames: Vec<Frame> = made
        .into_values()
        .filter(|f| {
            net.ancestors(f.object)
                .iter()
                .all(|a| !net.objects[a.0 as usize].collapsed)
        })
        .collect();
    frames.sort_by_key(|f| (depth[f.object.0 as usize], f.object.0));
    frames
}

/// Places that reference places stand for, or one for all the copies of their object, to be
/// marked as shared. The view of the net draws them
/// as any other: it has no objects to share them.
pub(crate) fn shared_places(net: &Net) -> std::collections::HashSet<PlaceId> {
    if net.view == petri_core::View::Net {
        return std::collections::HashSet::new();
    }
    let of_copies = (net.places.iter().enumerate())
        .filter(|(_, p)| p.shared && p.reference.is_none())
        .map(|(i, _)| place_id(i));
    stood_for(net).into_iter().chain(of_copies).collect()
}

/// Places that reference places stand for, in any copy of their objects.
pub(crate) fn stood_for(net: &Net) -> std::collections::HashSet<PlaceId> {
    (net.places.iter())
        .filter_map(|p| p.reference)
        .chain((0..net.places.len()).flat_map(|i| net.other_references(place_id(i))))
        .collect()
}

/// Places linked by a reference: (the reference, the place its line goes to: the one it stands
/// for, or another standing for the same).
pub(crate) fn links(net: &Net) -> impl Iterator<Item = (PlaceId, PlaceId)> + '_ {
    (0..net.places.len())
        .map(place_id)
        .filter_map(|p| Some((p, net.link_end(p)?)))
}

/// The object whose name band (or collapsed box) is at `p`; the topmost one.
pub(crate) fn object_at(frames: &[Frame], p: Pos2) -> Option<ObjectId> {
    frames
        .iter()
        .rev()
        .find(|f| f.title.contains(p))
        .map(|f| f.object)
}

/// Puts `nodes` into a new object and returns it. It lies in the innermost object around all of
/// them, if any.
pub(crate) fn make_object(net: &mut Net, nodes: &[Node]) -> ObjectId {
    group(net, &[], nodes)
}

/// Makes a new object holding `objects` (now inside it) and `nodes` (now its own), and returns
/// it. It lies in the innermost object around all of them, if any. An object among `objects`
/// that would end up inside itself is left where it is.
pub(crate) fn group(net: &mut Net, objects: &[ObjectId], nodes: &[Node]) -> ObjectId {
    // The objects around each item, nearest first.
    let mut chains: Vec<Vec<ObjectId>> = objects.iter().map(|&o| net.ancestors(o)).collect();
    for node in nodes {
        chains.push(match node.object(net) {
            Some(o) => std::iter::once(o).chain(net.ancestors(o)).collect(),
            None => Vec::new(),
        });
    }
    let around = chains.first().and_then(|first| {
        first
            .iter()
            .copied()
            .find(|o| chains.iter().all(|c| c.contains(o)) && !objects.contains(o))
    });
    let name = unique_name("Object", net.objects.iter().map(|o| o.name.as_str()));
    let object = net.add_object(name, 0);
    net.objects[object.0 as usize].parent = around;
    for &o in objects {
        if !net.within(object, o) {
            net.objects[o.0 as usize].parent = Some(object);
        }
    }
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
    // No name of its own: it is called as the place it stands for.
    let reference = net.add_place(String::new(), 0);
    let r = &mut net.places[reference.0 as usize];
    r.reference = Some(place);
    r.object = object;
    let at = geometry::snap(near, 10.0);
    r.position = [at.x, at.y];
    reference
}

/// Makes `from`, a place of its own, a reference place standing for `to`, a place of its own in
/// another object: one place, called in each object as before. Its tokens go to `to`, and the
/// reference places that stood for it stand for `to`.
fn join(net: &mut Net, from: PlaceId, to: PlaceId) -> Link {
    let (a, b) = (&net.places[from.0 as usize], &net.places[to.0 as usize]);
    if from == to || a.object == b.object {
        return Link::BothReal;
    }
    let marked = |p: &petri_core::Place| p.initial_tokens > 0 || p.tokens_symbol.is_some();
    if marked(a) && marked(b) {
        return Link::BothMarked;
    }
    if marked(a) {
        let (tokens, symbol) = (a.initial_tokens, a.tokens_symbol.clone());
        let b = &mut net.places[to.0 as usize];
        b.initial_tokens = tokens;
        b.tokens_symbol = symbol;
    }
    for place in &mut net.places {
        if place.reference == Some(from) {
            place.reference = Some(to);
            // Its line stays where it went.
            place.line.to = place.line.to.or(Some(from));
        }
        for own in &mut place.copy_references {
            if *own == Some(from) {
                *own = Some(to);
            }
        }
    }
    let same_name = net.places[to.0 as usize].name == net.places[from.0 as usize].name;
    let a = &mut net.places[from.0 as usize];
    a.reference = Some(to);
    a.line = petri_core::LinkLine::default();
    a.initial_tokens = 0;
    a.tokens_symbol = None;
    a.shared = false;
    if same_name {
        a.name.clear();
    }
    Link::Joined {
        reference: from,
        place: to,
    }
}

/// Takes the link of reference place `p` apart: it becomes a place of its own, without tokens,
/// called as it was. The reference places whose lines go to it stand for it from now on, so what
/// was drawn joined with it stays so. The reverse of linking two places.
pub(crate) fn unlink(net: &mut Net, p: PlaceId) {
    let target = net.resolve(p);
    if target == p {
        return;
    }
    let through = |net: &Net, mut at: PlaceId| {
        for _ in 0..net.places.len() {
            match net.link_end(at) {
                Some(next) if next == p => return true,
                Some(next) => at = next,
                None => break,
            }
        }
        false
    };
    let followers: Vec<usize> = (0..net.places.len())
        .filter(|&i| place_id(i) != p && net.resolve(place_id(i)) == target)
        .filter(|&i| through(net, place_id(i)))
        .collect();
    let name = net.place_name(p).to_owned();
    let original = net.places[target.0 as usize].name.clone();
    for i in followers {
        let place = &mut net.places[i];
        // One called as the place it stood for keeps that name.
        if place.name.trim().is_empty() && original != name {
            place.name.clone_from(&original);
        }
        place.reference = Some(p);
        place.line.to = place.line.to.filter(|&to| to != p);
    }
    let place = &mut net.places[p.0 as usize];
    place.reference = None;
    place.copy_references.clear();
    place.line = petri_core::LinkLine::default();
    place.name = name;
    place.initial_tokens = 0;
    place.tokens_symbol = None;
    crate::views::part(net, p);
}

/// Pairs of a transition `mine` holds and another one that takes tokens from the same place (the
/// same through reference places too): they may compete.
fn rivals(net: &Net, mine: impl Fn(TransitionId) -> bool) -> Vec<(TransitionId, TransitionId)> {
    let takes = |a: &&Arc| a.direction == Direction::Input && a.kind == "standard";
    let mut pairs = Vec::new();
    for a in net.arcs.iter().filter(takes).filter(|a| mine(a.transition)) {
        let place = net.resolve(a.place);
        for b in net.arcs.iter().filter(takes) {
            if b.transition != a.transition && net.resolve(b.place) == place {
                pairs.push((a.transition, b.transition));
            }
        }
    }
    pairs
}

/// Whether the priority of `t` decides a conflict: a transition with a different priority takes
/// tokens from a place `t` takes from, and the priorities of their objects do not decide first.
pub(crate) fn priority_decides(net: &Net, t: TransitionId) -> bool {
    let own = |t: TransitionId| net.transitions.get(t.0 as usize).map(|x| x.priority);
    rivals(net, |x| x == t)
        .into_iter()
        .any(|(a, b)| net.object_priority(a) == net.object_priority(b) && own(a) != own(b))
}

/// Whether the priority of object `o` decides a conflict: a transition of an object with a
/// different priority (or of none) takes tokens from a place one of its own takes from.
pub(crate) fn object_priority_decides(net: &Net, o: ObjectId) -> bool {
    // Without a priority anywhere, nothing to look for.
    if net.objects.iter().all(|x| x.priority == 0) {
        return false;
    }
    let mine = |t: TransitionId| Node::Transition(t).object(net) == Some(o);
    (rivals(net, mine).into_iter()).any(|(a, b)| net.object_priority(a) != net.object_priority(b))
}

/// What drawing a line from one place to another did. Places are linked through reference
/// places, not arcs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Link {
    /// `reference` now stands for `place`.
    Linked { reference: PlaceId, place: PlaceId },
    /// Two places of their own in different objects: the first became a reference place
    /// standing for the second, keeping its name (and giving it its tokens).
    Joined { reference: PlaceId, place: PlaceId },
    /// Two places of their own in one object, or both outside objects: nothing changed.
    BothReal,
    /// Two places of their own that both have tokens: nothing changed.
    BothMarked,
    /// The two were one place already: the line of `reference` now goes to `place`.
    Redrawn { reference: PlaceId, place: PlaceId },
    /// The same place, or joined by a line already.
    Already,
}

/// Links two places by making the reference place among them stand for the other one (for
/// the other's place, if both are references). Two places of their own in different objects
/// become one: `from` a reference place standing for `to`.
pub(crate) fn link(net: &mut Net, from: PlaceId, to: PlaceId) -> Link {
    let is_reference = |p: PlaceId| net.places[p.0 as usize].reference.is_some();
    let (reference, target) = match (is_reference(from), is_reference(to)) {
        (false, false) => return join(net, from, to),
        (true, _) => (from, net.resolve(to)),
        (false, true) => (to, from),
    };
    if reference == target || net.resolve(reference) == target {
        return match net.draw_link(from, to) {
            Some(reference) => Link::Redrawn {
                reference,
                place: net.link_end(reference).unwrap_or(target),
            },
            None => Link::Already,
        };
    }
    // Between two references, to the one the line was drawn to.
    connect_reference(net, reference, if reference == from { to } else { target });
    Link::Linked {
        reference,
        place: target,
    }
}

/// Makes `reference` stand for the place `to` is or stands for, with its line to `to`.
pub(crate) fn connect_reference(net: &mut Net, reference: PlaceId, to: PlaceId) {
    let target = net.resolve(to);
    let place = &mut net.places[reference.0 as usize];
    place.reference = Some(target);
    place.line = petri_core::LinkLine {
        to: (to != target && to != reference).then_some(to),
        ..petri_core::LinkLine::default()
    };
}

/// Copies object `o` with its nodes and the arcs between them, moved by `offset`, as a new
/// object named like it with the next free number. References to places of other objects stay
/// references to the same places. Returns the new object.
pub(crate) fn duplicate_object(net: &mut Net, o: ObjectId, offset: Vec2) -> Option<ObjectId> {
    net.objects.get(o.0 as usize)?;
    let items: Vec<Selection> = nodes_within(net, o)
        .into_iter()
        .map(Selection::Node)
        .collect();
    let mut fragment = extract(net, &items);
    // A reference to a place outside may have a name of its own; pasting knows the place by its
    // name, so it is called so on the way.
    let mut names = Vec::new();
    for place in &mut fragment.places {
        if let Some(r) = place.reference.filter(|r| r.0 & OUTSIDE != 0) {
            let there = net.places[(r.0 & !OUTSIDE) as usize].name.clone();
            let own = std::mem::replace(&mut place.name, there);
            names.push((own != place.name).then_some(own));
        } else {
            names.push(None);
        }
    }
    let first = net.places.len();
    // The copies keep the ids of the objects they came from, for now.
    let added = merge(net, &fragment, offset);
    for (place, own) in net.places[first..].iter_mut().zip(names) {
        if let Some(own) = own {
            place.name = own;
        }
    }
    // A copy of the object and of each object inside it, outer ones first; the copy lies
    // beside the original, the ones inside it inside the copy.
    let mut inner: Vec<ObjectId> = (0..net.objects.len())
        .map(|i| ObjectId(u32::try_from(i).unwrap_or(u32::MAX)))
        .filter(|&x| net.within(x, o))
        .collect();
    inner.sort_by_key(|&x| net.ancestors(x).len());
    let mut copies: HashMap<ObjectId, ObjectId> = HashMap::new();
    for old in inner {
        let object = net.objects[old.0 as usize].clone();
        let name = if old == o {
            free_name(&object.name, net.objects.iter().map(|o| o.name.as_str()))
        } else {
            object.name.clone()
        };
        let copy = net.add_object(name, object.priority);
        net.objects[copy.0 as usize].count = object.count;
        net.objects[copy.0 as usize].parent = if old == o {
            object.parent
        } else {
            object.parent.and_then(|p| copies.get(&p).copied())
        };
        copies.insert(old, copy);
    }
    for item in added {
        if let Selection::Node(node) = item
            && let Some(copy) = node.object(net).and_then(|old| copies.get(&old).copied())
        {
            node.set_object(net, Some(copy));
        }
    }
    copies.get(&o).copied()
}

/// How an arc is drawn: a polyline from the edge of its source to the edge of its target.
#[derive(Debug, Clone)]
pub(crate) struct ArcPath {
    pub(crate) points: Vec<Pos2>,
    /// Unit vector of the arc's direction where it reaches its target.
    pub(crate) end_direction: Vec2,
    /// Unit vector of its direction at the label.
    pub(crate) label_direction: Vec2,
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
                    label_direction: Vec2::X,
                    label: source.center(),
                };
            }
            let bends = bends(net, arc);
            if !bends.is_empty() {
                return bent_path(source, target, &bends);
            }
            // Shift sideways relative to place → transition, so opposite arcs do not cancel out.
            let place = Node::Place(arc.place).position(net);
            let transition = Node::Transition(arc.transition).position(net);
            let normal = (transition - place).normalized().rot90();
            path_between(source, target, normal * offset)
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

/// Changes the points arc `index` bends at in the view shown.
pub(crate) fn set_bends(net: &mut Net, index: usize, points: &[Pos2]) {
    let Some(arc) = net.arcs.get(index) else {
        return;
    };
    let from = Node::Transition(arc.transition).position(net);
    let steps = points.iter().map(|&p| p - from).map(|d| [d.x, d.y]);
    let steps = steps.collect();
    let view = net.view;
    *net.arcs[index].bends.get_mut(view) = steps;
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

/// A line through `bends`, from the edge of the source to the edge of the target.
fn bent_path(source: NodeShape, target: NodeShape, bends: &[Pos2]) -> ArcPath {
    let (a, b) = (source.center(), target.center());
    let (first, last) = (bends[0], bends[bends.len() - 1]);
    let start = (source.exit_along(a, (first - a).normalized())).unwrap_or(a);
    let dir = (b - last).normalized();
    let end = target.exit_along(b, -dir).unwrap_or(b);
    let mut points = vec![start];
    points.extend(bends);
    points.push(end);
    let (label, label_direction) = geometry::middle(&points).unwrap_or((start, dir));
    ArcPath {
        points,
        end_direction: dir,
        label_direction,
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
        label_direction: dir,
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
    arc.bends.reverse();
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
            // With the objects inside it.
            Selection::Object(o) => objects.extend(
                (0..net.objects.len())
                    .map(|i| ObjectId(u32::try_from(i).unwrap_or(u32::MAX)))
                    .filter(|&x| net.within(x, o)),
            ),
            // The nodes stay; no id shifts.
            Selection::Link(p) => {
                if (p.0 as usize) < net.places.len() {
                    unlink(net, p);
                }
            }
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
    fragment.crossings.clone_from(&net.crossings);
    fragment.move_crossings(&|p| places.get(&p).copied(), &|t| {
        transitions.get(&t).copied()
    });
    for place in &mut fragment.places {
        for own in place.copy_references.iter_mut().flatten() {
            *own = (places.get(own).copied()).unwrap_or(PlaceId(OUTSIDE | own.0));
        }
        if let Some(target) = place.reference {
            if !places.contains_key(&target) && place.name.trim().is_empty() {
                // Standing for a place outside the copy: named after it, so that pasting can
                // tell whether that place is still there.
                place.name = net.place_name(target).to_owned();
            }
            place.reference = Some(
                places
                    .get(&target)
                    .copied()
                    .unwrap_or(PlaceId(OUTSIDE | target.0)),
            );
            // A line to a place that is not copied goes to the one stood for.
            if let Some(to) = place.line.to {
                match places.get(&to) {
                    Some(&copy) => place.line.to = Some(copy),
                    None => place.line = petri_core::LinkLine::default(),
                }
            } else if !places.contains_key(&target) {
                place.line = petri_core::LinkLine::default();
            }
        }
    }
    // The parameters its fields are bound to go with it, for pasting into another net.
    fragment.symbols = net
        .symbols
        .iter()
        .filter(|s| fragment.uses_of_symbol(&s.name).count() > 0)
        .cloned()
        .collect();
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
    // Parameters the fragment's fields are bound to and this net lacks come with it; this
    // net's own keep their values.
    for symbol in &fragment.symbols {
        if net.symbol(&symbol.name).is_none() {
            net.symbols.push(symbol.clone());
        }
    }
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
        let name = if let Some(r) = reference {
            // No name of its own where it is the name of its place.
            if net
                .places
                .get(r.0 as usize)
                .is_some_and(|p| p.name == place.name)
            {
                String::new()
            } else {
                place.name.clone()
            }
        } else {
            free_name(&place.name, net.places.iter().map(|p| p.name.as_str()))
        };
        // The links of copies: to places of the copy, or outside it as the reference itself.
        let there = reference.is_some_and(|r| (r.0 as usize) < place_base);
        let copy_references = (place.copy_references.iter())
            .map(|own| {
                own.and_then(|r| {
                    let outside = PlaceId(r.0 & !OUTSIDE);
                    if r.0 & OUTSIDE != 0 {
                        (there && (outside.0 as usize) < place_base).then_some(outside)
                    } else {
                        ((r.0 as usize) < fragment.places.len())
                            .then(|| place_id(place_base + r.0 as usize))
                    }
                })
            })
            .collect();
        let object = object(place.object, net);
        let mut line = place.line.clone();
        line.to = line.to.map(|p| place_id(place_base + p.0 as usize));
        for route in [&mut line.objects, &mut line.folded] {
            for bend in &mut route.bends {
                *bend = shifted(*bend);
            }
        }
        net.places.push(petri_core::Place {
            name,
            line,
            position: shifted(place.position),
            layouts: petri_core::Layouts {
                net_label: place.layouts.net_label,
                ..petri_core::Layouts::default()
            },
            reference,
            copy_references,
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
            layouts: petri_core::Layouts {
                net_label: transition.layouts.net_label,
                net_turn: transition.layouts.net_turn,
                folded_turn: transition.layouts.folded_turn,
                ..petri_core::Layouts::default()
            },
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
    net.crossings
        .extend(fragment.crossings.iter().filter_map(|c| {
            c.moved(&|p| Some(place_id(place_base + p.0 as usize)), &|t| {
                Some(transition_id(transition_base + t.0 as usize))
            })
        }));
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
    fn an_arc_put_over_the_others_is_drawn_last_and_clicked_first() {
        let mut net = Net::new("order");
        for (y, z) in [(0.0, 100.0), (100.0, 0.0), (300.0, 300.0)] {
            let p = add_place(&mut net, Pos2::new(0.0, y));
            let t = add_transition(&mut net, Pos2::new(200.0, z));
            connect(&mut net, p, t, "standard");
        }
        let paths = arc_paths(&net);
        let middle = Pos2::new((paths[0].points[0].x + paths[0].points[1].x) / 2.0, 50.0);
        assert_eq!(drawing_order(&net.arcs), [0, 1, 2]);
        assert!(put_over(&mut net.arcs, &[0], true));
        assert_eq!(drawing_order(&net.arcs), [1, 2, 0]);
        assert_eq!(arc_at(&net.arcs, &paths, middle, 6.0), Some(0));
        // It is there already.
        assert!(!put_over(&mut net.arcs, &[0], true));
        assert!(put_over(&mut net.arcs, &[0], false));
        assert_eq!(drawing_order(&net.arcs), [0, 1, 2]);
        assert_eq!(arc_at(&net.arcs, &paths, middle, 6.0), Some(1));
        assert!(!put_over(&mut net.arcs, &[0, 1, 2], true));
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
        assert_eq!(
            arc_at(&net.arcs, &paths, Pos2::new(50.0, 2.0), 4.0),
            Some(0)
        );
        assert_eq!(arc_at(&net.arcs, &paths, Pos2::new(50.0, 30.0), 4.0), None);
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
    fn pasting_brings_the_parameters_the_copy_is_bound_to() {
        let mut net = Net::new("a");
        let p = add_place(&mut net, Pos2::ZERO);
        net.symbols = vec![
            petri_core::Symbol {
                name: "N".into(),
                value: 3.0,
            },
            petri_core::Symbol {
                name: "unused".into(),
                value: 1.0,
            },
        ];
        net.places[0].tokens_symbol = Some("N".into());
        let fragment = extract(&net, &[Selection::Node(p)]);
        assert_eq!(fragment.symbols.len(), 1);

        let mut other = Net::new("b");
        merge(&mut other, &fragment, Vec2::ZERO);
        assert_eq!(other.symbol("N").map(|s| s.value), Some(3.0));
        // A parameter of the same name already there keeps its value.
        let mut third = Net::new("c");
        third.symbols.push(petri_core::Symbol {
            name: "N".into(),
            value: 9.0,
        });
        merge(&mut third, &fragment, Vec2::ZERO);
        assert_eq!(third.symbols.len(), 1);
        assert_eq!(third.symbol("N").map(|s| s.value), Some(9.0));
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
    fn a_frame_holds_the_frames_inside_it_and_a_folded_one_hides_them() {
        let mut net = Net::new("nested");
        let bank = net.add_object("Bank", 0);
        let cashier = net.add_object("Cashier", 0);
        net.objects[cashier.0 as usize].parent = Some(bank);
        let queue = net.add_place("Queue", 1);
        net.places[queue.0 as usize].position = [0.0, 0.0];
        net.places[queue.0 as usize].object = Some(bank);
        let serve = net.add_transition("Serve", 0);
        net.transitions[serve.0 as usize].position = [200.0, 0.0];
        net.transitions[serve.0 as usize].object = Some(cashier);
        net.add_input(queue, serve, 1, "standard");

        let frames = frames(&net);
        assert_eq!(frames.len(), 2);
        // The outer one first, so the inner one is drawn on top of it.
        let (outer, inner) = (frames[0], frames[1]);
        assert_eq!((outer.object, inner.object), (bank, cashier));
        assert!(outer.rect.contains_rect(inner.rect.union(inner.title)));
        assert_eq!(nodes_within(&net, bank).len(), 2);
        assert_eq!(members(&net, bank), vec![Node::Place(queue)]);
        assert_eq!(
            selected_nodes(&net, &[Selection::Object(bank)]).len(),
            2,
            "selecting the bank takes the cashier's nodes too"
        );

        // Folded, the bank is one box: the cashier's frame and nodes are inside it.
        net.objects[bank.0 as usize].collapsed = true;
        let frames = super::frames(&net);
        assert_eq!(frames.len(), 1);
        assert!(frames[0].collapsed);
        assert!(!Node::Transition(serve).visible(&net));
        assert_eq!(Node::Transition(serve).folded_into(&net), Some(bank));
        // Folding the cashier too changes nothing: the outermost fold wins.
        net.objects[cashier.0 as usize].collapsed = true;
        assert_eq!(Node::Transition(serve).folded_into(&net), Some(bank));
        assert_eq!(super::frames(&net).len(), 1);
        // Only the cashier folded: the bank's frame holds the cashier's box.
        net.objects[bank.0 as usize].collapsed = false;
        let frames = super::frames(&net);
        assert_eq!(frames.len(), 2);
        assert!(frames[1].collapsed && !frames[0].collapsed);
        assert!(frames[0].rect.contains_rect(frames[1].rect));
        assert!(Node::Place(queue).visible(&net));
        assert!(!Node::Transition(serve).visible(&net));
    }

    /// A bank: a hall with a queue, and a cashier in the hall serving from it.
    fn bank() -> (Net, ObjectId, ObjectId) {
        let mut net = Net::new("bank");
        let hall = net.add_object("Hall", 0);
        let cashier = net.add_object("Cashier", 2);
        net.objects[cashier.0 as usize].parent = Some(hall);
        let queue = net.add_place("Queue", 1);
        net.places[queue.0 as usize].object = Some(hall);
        let reference = net.add_place("Queue", 0);
        net.places[reference.0 as usize].reference = Some(queue);
        net.places[reference.0 as usize].object = Some(cashier);
        let serve = net.add_transition("Serve", 0);
        net.transitions[serve.0 as usize].object = Some(cashier);
        net.add_input(reference, serve, 1, "standard");
        (net, hall, cashier)
    }

    #[test]
    fn grouping_objects_nests_them_where_they_were() {
        let (mut net, hall, cashier) = bank();
        // A second cashier beside the first, and both grouped: the group is in the hall.
        let other = duplicate_object(&mut net, cashier, Vec2::new(0.0, 100.0)).unwrap();
        assert_eq!(net.objects[other.0 as usize].parent, Some(hall));
        let counter = group(&mut net, &[cashier, other], &[]);
        assert_eq!(net.objects[counter.0 as usize].parent, Some(hall));
        assert_eq!(net.objects[cashier.0 as usize].parent, Some(counter));
        assert_eq!(net.objects[other.0 as usize].parent, Some(counter));
        assert_eq!(net.object_path(cashier), "Hall.Object1.Cashier");
        // The hall's queue and its counter: the new object is at the top level.
        let queue = Node::Place(PlaceId(0));
        let both = group(&mut net, &[counter], &[queue]);
        assert_eq!(net.objects[both.0 as usize].parent, Some(hall));
        // An object cannot go inside what lies inside it.
        let outer = group(&mut net, &[hall], &[]);
        assert_eq!(net.objects[outer.0 as usize].parent, None);
        assert!(net.within(cashier, outer));
        net.validate(&petri_core::ArcKindRegistry::with_builtins())
            .unwrap();
    }

    #[test]
    fn a_copy_takes_the_objects_inside_and_its_own_links() {
        let (mut net, hall, cashier) = bank();
        let copy = duplicate_object(&mut net, hall, Vec2::new(300.0, 0.0)).unwrap();
        assert_eq!(net.objects.len(), 4);
        assert_eq!(net.objects[copy.0 as usize].parent, None);
        let inner = net.children(Some(copy));
        assert_eq!(inner.len(), 1);
        assert_eq!(net.objects[inner[0].0 as usize].name, "Cashier");
        assert_eq!(net.objects[inner[0].0 as usize].priority, 2);
        assert_eq!(nodes_within(&net, copy).len(), 3);
        // The copied cashier takes from the copied queue, not the original one.
        let reference = members(&net, inner[0])
            .into_iter()
            .find_map(|n| match n {
                Node::Place(p) if net.places[p.0 as usize].reference.is_some() => Some(p),
                _ => None,
            })
            .unwrap();
        let target = net.resolve(reference);
        assert_eq!(Node::Place(target).object(&net), Some(copy));
        assert_eq!(nodes_within(&net, hall).len(), 3);
        let _ = cashier;
    }

    #[test]
    fn deleting_an_object_deletes_what_is_inside() {
        let (mut net, hall, _) = bank();
        net.add_place("Outside", 0);
        delete_all(&mut net, &[Selection::Object(hall)]);
        assert!(net.objects.is_empty());
        assert_eq!(net.places.len(), 1);
        assert!(net.transitions.is_empty());
    }

    #[test]
    fn frames_and_boxes_lie_on_the_grid() {
        let (mut net, source, ..) = shop();
        let on_grid = |r: Rect| {
            [r.min.x, r.min.y, r.max.x, r.max.y]
                .iter()
                .all(|v| (v / FRAME_GRID).fract() == 0.0)
        };
        assert!(
            frames(&net)
                .iter()
                .all(|f| on_grid(f.rect) && on_grid(f.title))
        );
        net.objects[source.0 as usize].collapsed = true;
        assert!(frames(&net).iter().all(|f| on_grid(f.rect)));
    }

    #[test]
    fn a_folded_object_shows_its_linked_places_as_ports_facing_their_links() {
        let (mut net, source, server, queue, reference) = shop();
        let ports = |net: &Net| crate::links::drawing(net, &frames(net)).ports;
        assert!(ports(&net).is_empty());
        net.objects[server.0 as usize].collapsed = true;
        let ports_now = ports(&net);
        assert_eq!(ports_now.len(), 1);
        // The reference, on the left of the box: its place is to the left.
        assert_eq!(ports_now[0].place, reference);
        assert_eq!(ports_now[0].outward, -Vec2::X);
        net.objects[source.0 as usize].collapsed = true;
        let frames = frames(&net);
        let ports = ports(&net);
        assert_eq!(ports.len(), 2);
        let queue_port = ports.iter().find(|p| p.place == queue).unwrap();
        assert_eq!(queue_port.outward, Vec2::X);
        assert_eq!(queue_port.at.x, frames[0].rect.max.x);
    }

    #[test]
    fn an_objects_priority_decides_before_those_of_its_transitions() {
        let (mut net, source, server, queue, reference) = shop();
        let own = net.add_transition("Other", 5);
        Node::Transition(own).set_object(&mut net, Some(source));
        net.add_input(queue, own, 1, "standard");
        let takes = net.add_transition("Take", 1);
        Node::Transition(takes).set_object(&mut net, Some(server));
        net.add_input(reference, takes, 1, "standard");
        assert!(priority_decides(&net, own));
        assert!(!object_priority_decides(&net, source));
        net.objects[server.0 as usize].priority = 1;
        assert!(object_priority_decides(&net, source) && object_priority_decides(&net, server));
        assert!(net.object_priority(takes) > net.object_priority(own));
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
        // Both outside objects: not joined.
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

    #[test]
    fn a_priority_decides_where_transitions_of_other_priorities_take_the_same_place() {
        let mut net = Net::new("conflict");
        let position = net.add_place("Position", 0);
        let free = net.add_place("Free", 1);
        let process = net.add_transition("Processing", 1);
        let moving = net.add_transition("Moving", 0);
        let other = net.add_transition("Other", 0);
        net.add_input(position, process, 1, "standard");
        net.add_input(free, process, 1, "standard");
        net.add_input(position, moving, 1, "standard");
        net.add_input(free, other, 1, "information");
        assert!(priority_decides(&net, moving));
        assert!(priority_decides(&net, process));
        // Only reading Free: no conflict.
        assert!(!priority_decides(&net, other));
        // Equal priorities: nothing to decide.
        net.transitions[process.0 as usize].priority = 0;
        assert!(!priority_decides(&net, moving));
    }

    #[test]
    fn a_line_between_places_of_different_objects_joins_them() {
        let mut net = Net::new("join");
        let one = net.add_object("Object1", 0);
        let two = net.add_object("Object2", 0);
        let place = |net: &mut Net, name: &str, object, tokens| {
            let p = net.add_place(name, tokens);
            net.places[p.0 as usize].object = Some(object);
            p
        };
        let income = place(&mut net, "Income", one, 2);
        let position = place(&mut net, "Position 1", two, 0);
        let elsewhere = add_reference(&mut net, income, Some(two));
        assert_eq!(
            link(&mut net, income, position),
            Link::Joined {
                reference: income,
                place: position
            }
        );
        // One place, called in each object as before, with the tokens.
        assert_eq!(net.resolve(income), position);
        assert_eq!(net.place_name(income), "Income");
        assert_eq!(net.place_name(position), "Position 1");
        assert_eq!(net.places[position.0 as usize].initial_tokens, 2);
        assert_eq!(net.places[income.0 as usize].initial_tokens, 0);
        // What stood for it stands for the joined place.
        assert_eq!(net.resolve(elsewhere), position);

        // Both with tokens: refused; in one object: refused.
        let a = place(&mut net, "A", one, 1);
        let b = place(&mut net, "B", two, 1);
        assert_eq!(link(&mut net, a, b), Link::BothMarked);
        let c = place(&mut net, "C", one, 0);
        assert_eq!(link(&mut net, a, c), Link::BothReal);
        assert_eq!(net.places[a.0 as usize].reference, None);
    }
}

/// A node's index as its id.
fn node_id(i: usize) -> u32 {
    u32::try_from(i).unwrap_or(u32::MAX)
}

/// Every node of `net`.
pub(crate) fn all_nodes(net: &Net) -> Vec<Node> {
    let places = (0..net.places.len()).map(|i| Node::Place(PlaceId(node_id(i))));
    let transitions =
        (0..net.transitions.len()).map(|i| Node::Transition(TransitionId(node_id(i))));
    places.chain(transitions).collect()
}

/// The nodes of `object` and of the objects inside it.
pub(crate) fn object_nodes(net: &Net, object: ObjectId) -> Vec<Node> {
    let inside = |o: Option<ObjectId>| o.is_some_and(|o| net.within(o, object));
    let places = (0..net.places.len())
        .filter(|&i| inside(net.places[i].object))
        .map(|i| Node::Place(PlaceId(node_id(i))));
    let transitions = (0..net.transitions.len())
        .filter(|&i| inside(net.transitions[i].object))
        .map(|i| Node::Transition(TransitionId(node_id(i))));
    places.chain(transitions).collect()
}

/// What keeps `nodes` from being a finished Petri object, in words, or nothing. A finished one
/// has nodes; every transition takes tokens by an input arc that consumes them (an information,
/// inhibitor, hold or dynamic-priority arc takes none) and puts tokens out by an output arc;
/// every place has an arc, or is used through a reference place that has one.
pub(crate) fn unfinished(
    net: &Net,
    registry: &petri_core::ArcKindRegistry,
    nodes: &[Node],
) -> Vec<String> {
    if nodes.is_empty() {
        return vec!["it has no places or transitions".to_owned()];
    }
    let takes = |a: &Arc| {
        a.direction == Direction::Input
            && registry
                .get(&a.kind)
                .is_some_and(|k| k.consumes(a.weight, u64::MAX) > 0)
    };
    let mut no_input = Vec::new();
    let mut no_output = Vec::new();
    let mut loose = Vec::new();
    for &node in nodes {
        match node {
            Node::Transition(t) => {
                let Some(transition) = net.transitions.get(t.0 as usize) else {
                    continue;
                };
                let arcs = || net.arcs.iter().filter(|a| a.transition == t);
                if !arcs().any(takes) {
                    no_input.push(transition.name.clone());
                }
                if !arcs().any(|a| a.direction == Direction::Output) {
                    no_output.push(transition.name.clone());
                }
            }
            Node::Place(p) => {
                let Some(place) = net.places.get(p.0 as usize) else {
                    continue;
                };
                // A reference place and the place it stands for are one place.
                let real = place.reference.unwrap_or(p);
                let same = |q: PlaceId| {
                    q == real
                        || net.places.get(q.0 as usize).and_then(|x| x.reference) == Some(real)
                };
                if !net.arcs.iter().any(|a| same(a.place)) {
                    loose.push(place.name.clone());
                }
            }
        }
    }
    let list = |names: &[String]| names.join(", ");
    let mut problems = Vec::new();
    if !no_input.is_empty() {
        problems.push(format!(
            "{} {} no tokens (an input arc that consumes them, not an information or a special one)",
            list(&no_input),
            if no_input.len() == 1 { "takes" } else { "take" }
        ));
    }
    if !no_output.is_empty() {
        problems.push(format!(
            "{} {} no tokens out (an output arc)",
            list(&no_output),
            if no_output.len() == 1 { "puts" } else { "put" }
        ));
    }
    if !loose.is_empty() {
        problems.push(format!(
            "{} {} connected to nothing",
            list(&loose),
            if loose.len() == 1 { "is" } else { "are" }
        ));
    }
    problems
}

#[cfg(test)]
mod unfinished_tests {
    use super::*;
    use petri_core::ArcKindRegistry;

    fn arc(place: u32, transition: u32, direction: Direction, kind: &str) -> Arc {
        Arc {
            place: PlaceId(place),
            transition: TransitionId(transition),
            direction,
            weight: 1,
            kind: kind.to_owned(),
            weight_symbol: None,
            bends: petri_core::ArcBends::default(),
            color: None,
            order: 0,
        }
    }

    /// P0 → T0 → P1, all in no object.
    fn chain() -> Net {
        let mut net = Net::default();
        net.add_place("P0", 1);
        net.add_place("P1", 0);
        net.add_transition("T0", 0);
        net.arcs.push(arc(0, 0, Direction::Input, "standard"));
        net.arcs.push(arc(1, 0, Direction::Output, "standard"));
        net
    }

    fn all(net: &Net) -> Vec<Node> {
        all_nodes(net)
    }

    #[test]
    fn a_chain_is_finished() {
        let net = chain();
        assert!(unfinished(&net, &ArcKindRegistry::with_builtins(), &all(&net)).is_empty());
    }

    #[test]
    fn nothing_is_not_an_object() {
        let net = Net::default();
        assert_eq!(
            unfinished(&net, &ArcKindRegistry::with_builtins(), &[]).len(),
            1
        );
    }

    #[test]
    fn nodes_without_arcs_are_named() {
        let mut net = Net::default();
        net.add_place("P1", 0);
        net.add_place("P2", 0);
        net.add_transition("T1", 0);
        let problems = unfinished(&net, &ArcKindRegistry::with_builtins(), &all(&net));
        assert_eq!(problems.len(), 3, "{problems:?}");
        assert!(problems[0].starts_with("T1 takes no tokens"));
        assert!(problems[1].starts_with("T1 puts no tokens out"));
        assert!(problems[2].starts_with("P1, P2 are connected to nothing"));
    }

    #[test]
    fn an_arc_that_takes_nothing_is_no_input() {
        let registry = ArcKindRegistry::with_builtins();
        for kind in ["information", "inhibitor", "hold", "dynamic-priority"] {
            let mut net = chain();
            net.arcs[0].kind = kind.to_owned();
            let problems = unfinished(&net, &registry, &all(&net));
            assert_eq!(problems.len(), 1, "{kind}: {problems:?}");
            assert!(problems[0].starts_with("T0 takes no tokens"), "{kind}");
        }
    }

    #[test]
    fn a_place_used_through_a_reference_is_connected() {
        let mut net = chain();
        // P2 has no arc of its own; the reference R stands for it and has one.
        net.add_place("P2", 0);
        let r = net.add_place("R", 0);
        net.places[r.0 as usize].reference = Some(PlaceId(2));
        net.arcs.push(arc(r.0, 0, Direction::Input, "standard"));
        assert!(unfinished(&net, &ArcKindRegistry::with_builtins(), &all(&net)).is_empty());
    }
}
