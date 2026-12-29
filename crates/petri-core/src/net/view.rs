//! The views of a net and what each keeps: positions, routes of links.

use super::node::PlaceId;
use crate::Rgb;
use serde::{Deserialize, Serialize};

/// Where a node's name is drawn relative to the node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum LabelPosition {
    /// Chosen by the editor so that arcs and other nodes do not cover it.
    #[default]
    Auto,
    North,
    NorthEast,
    East,
    SouthEast,
    South,
    SouthWest,
    West,
    NorthWest,
}

/// How a transition bar is drawn. Not used by the firing rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Orientation {
    /// A tall bar: arcs usually come from the left and right.
    #[default]
    Vertical,
    /// A wide bar: arcs usually come from above and below.
    Horizontal,
}

/// Which drawing of the net is shown: the net has three, and the nodes' `position` is that of the
/// one shown (see [`Net::view`](crate::Net::view)); the others are kept in [`Layouts`]. Not used by the firing
/// rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum View {
    /// The Petri net the model stands for: no objects, each reference place drawn as the place it
    /// stands for.
    Net,
    /// The Petri objects with their contents.
    #[default]
    Objects,
    /// The Petri objects folded into boxes.
    Folded,
}

impl View {
    pub const ALL: [View; 3] = [View::Net, View::Objects, View::Folded];

    /// A lowercase name, as files and tools spell it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            View::Net => "net",
            View::Objects => "objects",
            View::Folded => "folded",
        }
    }

    /// The view named `name` (see [`View::name`]).
    #[must_use]
    pub fn named(name: &str) -> Option<View> {
        View::ALL.into_iter().find(|v| v.name() == name)
    }
}

/// Where a node is drawn in the views not shown (see [`View`]); `None` where it has no place
/// of its own there yet. In the folded view a node inside an object lies where its object's box
/// puts it (see [`PetriObject::folded_offset`](crate::PetriObject::folded_offset)); only the others have a place of their own.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Layouts {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objects: Option<[f32; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded: Option<[f32; 2]>,
    /// Where its name is drawn in the view of the net, if not as in the others.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net_label: Option<LabelPosition>,
    /// How a transition's bar is drawn in the view of the net, if not as in that of the objects
    /// (see [`Transition::turn`](crate::Transition::turn)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub net_turn: Option<Orientation>,
    /// How it is drawn in the folded view, if not as in that of the objects.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folded_turn: Option<Orientation>,
    /// How each copy of it is drawn in the view of the net, by the number of the copy, if it is in
    /// an object ×N (see [`PetriObject::count`](crate::PetriObject::count)).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<CopyLook>,
}

/// How one copy of a node is drawn in the view of the net. The firing rules do not use it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CopyLook {
    /// Where; chosen by the program if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub at: Option<[f32; 2]>,
    /// Where its name is, if not as the node's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<LabelPosition>,
    /// How a transition's bar is turned, if not as the node's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Orientation>,
    /// What it is called there; the node's name with the number of the copy if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// Its colours there, those that are not the node's.
    #[serde(default, skip_serializing_if = "NodeColors::is_empty")]
    pub color: NodeColors,
}

/// The colours a place or a transition is drawn in; the usual ones where `None`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct NodeColors {
    /// Of its outline.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outline: Option<Rgb>,
    /// Of what is inside it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fill: Option<Rgb>,
}

impl NodeColors {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// These, and those of `other` where there is none.
    #[must_use]
    pub fn or(self, other: Self) -> Self {
        Self {
            outline: self.outline.or(other.outline),
            fill: self.fill.or(other.fill),
        }
    }

    /// Those that differ from the ones of `other`.
    #[must_use]
    pub fn unlike(self, other: Self) -> Self {
        Self {
            outline: self.outline.filter(|_| self.outline != other.outline),
            fill: self.fill.filter(|_| self.fill != other.fill),
        }
    }
}

impl Layouts {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    #[must_use]
    pub fn get(&self, view: View) -> Option<[f32; 2]> {
        match view {
            View::Net => self.net,
            View::Objects => self.objects,
            View::Folded => self.folded,
        }
    }

    pub fn set(&mut self, view: View, at: Option<[f32; 2]>) {
        match view {
            View::Net => self.net = at,
            View::Objects => self.objects = at,
            View::Folded => self.folded = at,
        }
    }
}

/// A side of an object's box.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// Where on an object's box a line ends: the side, and how far from its middle (down or to the
/// right, in diagram units).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct PortSpot {
    pub side: Side,
    pub along: f32,
}

/// The way of a link's line in one view.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Route {
    /// The points it bends at, from the reference place on.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bends: Vec<[f32; 2]>,
    /// Where it leaves the box the reference place is folded into; chosen by the program if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from: Option<PortSpot>,
    /// Where it reaches the box of the place at its other end; chosen by the program if none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<PortSpot>,
    /// Whether the other lines stay where they are as if the program still chose `from` and `to`:
    /// then a spot moved by hand moves no other.
    #[serde(default, skip_serializing_if = "neither")]
    pub beside: [bool; 2],
}

/// Serde wants a reference.
#[allow(clippy::trivially_copy_pass_by_ref)]
fn neither(both: &[bool; 2]) -> bool {
    *both == [false; 2]
}

impl Route {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// How the link of a reference place is drawn. The firing rules do not use it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LinkLine {
    /// The place its line goes to: another place standing for the same one. The place it stands
    /// for if none (see [`Net::link_end`](crate::Net::link_end)).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub to: Option<PlaceId>,
    /// Its way in the view of the objects.
    #[serde(default, skip_serializing_if = "Route::is_empty")]
    pub objects: Route,
    /// Its way in the folded view.
    #[serde(default, skip_serializing_if = "Route::is_empty")]
    pub folded: Route,
    /// Its colour, in every view; `None`: the usual one of links.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<Rgb>,
}

impl LinkLine {
    /// A straight line in the colour of this one, to `to` or to the place stood for: for a link
    /// that leads elsewhere now.
    #[must_use]
    pub fn redrawn(&self, to: Option<PlaceId>) -> Self {
        Self {
            to,
            color: self.color,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// The way in `view`. The view of the net draws no links; it has the way of the objects.
    #[must_use]
    pub fn route(&self, view: View) -> &Route {
        match view {
            View::Folded => &self.folded,
            View::Net | View::Objects => &self.objects,
        }
    }

    pub fn route_mut(&mut self, view: View) -> &mut Route {
        match view {
            View::Folded => &mut self.folded,
            View::Net | View::Objects => &mut self.objects,
        }
    }
}
