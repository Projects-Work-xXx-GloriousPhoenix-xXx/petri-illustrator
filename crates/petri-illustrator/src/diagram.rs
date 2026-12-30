//! The net as a diagram: nodes and arcs with their positions, hit-testing and edits.
//! No drawing and no egui state here, so it can be tested on its own.

mod arcs;
mod checks;
mod editing;
mod frames;
mod objects;
pub(crate) mod rings;

#[cfg(test)]
mod tests;

#[cfg(test)]
mod unfinished_tests;

use crate::geometry::NodeShape;
use eframe::egui::{Pos2, Vec2};
use petri_core::{LabelPosition, Net, NodeColors, ObjectId, PlaceId, TransitionId};

pub(crate) use arcs::{
    ArcPath, Connect, add_bend, arc_at, arc_paths, arcs_of_copies, bends, connect, drawing_order,
    end_node, ends, hold_bends, may_put_all, put_over, remove_bend, reverse, set_bends, set_end,
    tidy_bend,
};
pub(crate) use checks::{object_priority_decides, priority_decides, unfinished};
pub(crate) use editing::{
    add_place, add_transition, delete_all, extract, merge, select_all, select_in_rect, unique_name,
    with_references,
};
pub(crate) use frames::{Frame, center, folded, frames, stacked};
pub(crate) use objects::{
    Link, add_reference, connect_reference, duplicate_object, group, link, link_next, links,
    make_object, object_at, shared_places, stood_for, unlink,
};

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

    /// The colours of its own.
    pub(crate) fn color(self, net: &Net) -> NodeColors {
        match self {
            Self::Place(id) => net.places[id.0 as usize].color,
            Self::Transition(id) => net.transitions[id.0 as usize].color,
        }
    }

    /// The colours it is drawn in, where not the usual ones.
    pub(crate) fn drawn_color(self, net: &Net) -> NodeColors {
        match self {
            Self::Place(id) => net.place_color(id),
            Self::Transition(_) => self.color(net),
        }
    }

    pub(crate) fn color_mut(self, net: &mut Net) -> &mut NodeColors {
        match self {
            Self::Place(id) => &mut net.places[id.0 as usize].color,
            Self::Transition(id) => &mut net.transitions[id.0 as usize].color,
        }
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
            // The end of a copy is where the next one starts, not this one.
            return !matches!(self, Self::Place(id)
                if net.places[id.0 as usize].reference.is_some() && net.next_copy_of(id).is_none());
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
