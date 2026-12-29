//! Instances turned by a quarter or more.

use super::adopt::{NodeKey, instance_key, pattern_node_key};
use super::instance_root;
use crate::diagram;
use crate::diagram::Node;
use eframe::egui::{Pos2, Vec2};
use petri_core::{Arc, Net, Orientation};

/// The turn of an instance's layout: a rotation by whole degrees, clockwise on the screen.
#[derive(Clone, Copy)]
pub(crate) struct Turn {
    pub(super) degrees: f32,
    cos: f32,
    sin: f32,
}

impl Turn {
    pub(crate) fn new(degrees: f32) -> Self {
        let degrees = degrees.rem_euclid(360.0);
        let (sin, cos) = match degrees {
            // Quarter turns exactly, without rounding errors.
            0.0 => (0.0, 1.0),
            90.0 => (1.0, 0.0),
            180.0 => (0.0, -1.0),
            270.0 => (-1.0, 0.0),
            _ => degrees.to_radians().sin_cos(),
        };
        Self { degrees, cos, sin }
    }

    /// `v` turned (y points down, so a positive angle turns clockwise on the screen).
    pub(crate) fn apply(self, v: Vec2) -> Vec2 {
        Vec2::new(
            v.x * self.cos - v.y * self.sin,
            v.x * self.sin + v.y * self.cos,
        )
    }

    /// `v` turned back.
    pub(crate) fn undo(self, v: Vec2) -> Vec2 {
        Vec2::new(
            v.x * self.cos + v.y * self.sin,
            -v.x * self.sin + v.y * self.cos,
        )
    }

    /// `v` in whole squares of the grid, if turned; an unturned layout stays as its template
    /// has it.
    pub(crate) fn snap(self, v: Vec2) -> Vec2 {
        if self.degrees == 0.0 {
            v
        } else {
            (v / GRID).round() * GRID
        }
    }

    /// A transition's bar turned to the nearest of the two orientations.
    pub(crate) fn orientation(self, o: Orientation) -> Orientation {
        let quarters = (self.degrees / 90.0).round() as i32;
        match (quarters % 2 == 1, o) {
            (false, o) => o,
            (true, Orientation::Vertical) => Orientation::Horizontal,
            (true, Orientation::Horizontal) => Orientation::Vertical,
        }
    }
}

/// The grid that turned instances lie on.
pub(super) const GRID: f32 = 20.0;

pub(crate) fn pattern_center(pattern: &Net) -> Pos2 {
    diagram::center(pattern).unwrap_or(Pos2::ZERO)
}

/// The bends an instance turned by `turn` gives its arc for `arc` of the template. The view of the
/// net has bends of its own.
pub(super) fn turned_bends(arc: &Arc, turn: Turn) -> petri_core::ArcBends {
    let turned = |b: &[f32; 2]| {
        let v = turn.apply(Vec2::new(b[0], b[1]));
        [v.x, v.y]
    };
    petri_core::ArcBends {
        objects: arc.bends.objects.iter().map(turned).collect(),
        objects_ends: arc.bends.objects_ends.map(|b| turned(&b)),
        ..petri_core::ArcBends::default()
    }
}

/// What the template of an instance chooses for a crossing of two of the instance's arcs.
pub(crate) fn crossing_look(
    net: &Net,
    lines: [petri_core::LineId; 2],
    nth: u32,
) -> Option<petri_core::CrossingLook> {
    use petri_core::LineId;
    if net.view == petri_core::View::Net || net.templates.iter().all(|t| t.net.crossings.is_empty())
    {
        return None;
    }
    let root = |line: LineId| match line {
        LineId::Arc { transition, .. } => {
            (Node::Transition(transition).object(net)).and_then(|object| instance_root(net, object))
        }
        LineId::Link(_) => None,
    };
    let instance = root(lines[0]).filter(|_| root(lines[0]) == root(lines[1]))?;
    let name = net.objects[instance.0 as usize].template.as_ref()?;
    let pattern = &net.templates.iter().find(|t| t.name == *name)?.net;
    // An arc by the keys of its ends and its direction.
    let keys = |line: LineId, key: &dyn Fn(Node) -> NodeKey| match line {
        LineId::Arc {
            place,
            transition,
            direction,
        } => Some((
            key(Node::Place(place)),
            key(Node::Transition(transition)),
            direction,
        )),
        LineId::Link(_) => None,
    };
    let wanted = lines.map(|l| keys(l, &|n| instance_key(net, instance, n)));
    (pattern.crossings.iter())
        .filter(|c| c.nth == nth && c.view == pattern.view)
        .find(|c| {
            let [a, b] = c.lines.map(|l| keys(l, &|n| pattern_node_key(pattern, n)));
            a.is_some() && b.is_some() && (wanted == [a, b] || wanted == [b, a])
        })
        .copied()
}
