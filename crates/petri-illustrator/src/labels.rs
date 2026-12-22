//! Where node names are drawn: in a fixed direction chosen by the user, or automatically on the
//! side least covered by arcs, other nodes and other labels.

use crate::i18n::tr;
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{LabelPosition, Net};

use crate::diagram::{self, ArcPath, Node};
use crate::geometry::{self, NodeShape};

/// Space between a node and its label, in diagram units.
const GAP: f32 = 3.0;

/// How far an arc must stay from a label not to touch its text: an arc along the edge of the
/// label's box (a pair of arcs drawn apart, say) still runs through the letters.
const ARC_CLEARANCE: f32 = 2.5;

/// Directions tried by [`LabelPosition::Auto`], most preferred first.
const AUTO_ORDER: [LabelPosition; 8] = [
    LabelPosition::South,
    LabelPosition::North,
    LabelPosition::East,
    LabelPosition::West,
    LabelPosition::SouthEast,
    LabelPosition::NorthEast,
    LabelPosition::SouthWest,
    LabelPosition::NorthWest,
];

/// The 3×3 picker layout: rows top to bottom, `Auto` in the middle.
pub(crate) const PICKER: [[LabelPosition; 3]; 3] = [
    [
        LabelPosition::NorthWest,
        LabelPosition::North,
        LabelPosition::NorthEast,
    ],
    [
        LabelPosition::West,
        LabelPosition::Auto,
        LabelPosition::East,
    ],
    [
        LabelPosition::SouthWest,
        LabelPosition::South,
        LabelPosition::SouthEast,
    ],
];

pub(crate) fn describe(position: LabelPosition) -> &'static str {
    match position {
        LabelPosition::Auto => tr("Automatic: the side not covered by arcs or other nodes"),
        LabelPosition::North => tr("Above"),
        LabelPosition::NorthEast => tr("Above right"),
        LabelPosition::East => tr("Right"),
        LabelPosition::SouthEast => tr("Below right"),
        LabelPosition::South => tr("Below"),
        LabelPosition::SouthWest => tr("Below left"),
        LabelPosition::West => tr("Left"),
        LabelPosition::NorthWest => tr("Above left"),
    }
}

/// Unit steps (−1, 0 or 1 on each axis, y down) of a direction; `None` for `Auto`.
pub(crate) fn direction(position: LabelPosition) -> Option<Vec2> {
    let (x, y) = match position {
        LabelPosition::Auto => return None,
        LabelPosition::North => (0.0, -1.0),
        LabelPosition::NorthEast => (1.0, -1.0),
        LabelPosition::East => (1.0, 0.0),
        LabelPosition::SouthEast => (1.0, 1.0),
        LabelPosition::South => (0.0, 1.0),
        LabelPosition::SouthWest => (-1.0, 1.0),
        LabelPosition::West => (-1.0, 0.0),
        LabelPosition::NorthWest => (-1.0, -1.0),
    };
    Some(Vec2::new(x, y))
}

/// A placed label, in diagram units.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Label {
    pub(crate) node: Node,
    pub(crate) rect: Rect,
    /// Direction from the node, for aligning the text lines.
    pub(crate) direction: Vec2,
}

/// The rectangle of a label of `size` next to `shape`, towards `dir`.
fn rect_for(shape: NodeShape, dir: Vec2, size: Vec2) -> Rect {
    let base = match shape {
        NodeShape::Circle { center, radius } => center + dir.normalized() * (radius + GAP),
        NodeShape::Box { center, half } => {
            center + Vec2::new(dir.x * (half.x + GAP), dir.y * (half.y + GAP))
        }
    };
    let along = |base: f32, step: f32, size: f32| {
        if step < 0.0 {
            base - size
        } else if step > 0.0 {
            base
        } else {
            base - size / 2.0
        }
    };
    Rect::from_min_size(
        Pos2::new(along(base.x, dir.x, size.x), along(base.y, dir.y, size.y)),
        size,
    )
}

/// Places the labels of all nodes. `size_of` gives each label's size in diagram units.
pub(crate) fn place(net: &Net, paths: &[ArcPath], size_of: impl Fn(Node) -> Vec2) -> Vec<Label> {
    let shapes: Vec<(Node, NodeShape)> = diagram::nodes(net)
        .filter(|n| n.visible(net))
        .map(|n| (n, n.shape(net)))
        .collect();
    let segments: Vec<(Pos2, Pos2)> = paths
        .iter()
        .flat_map(|p| p.points.windows(2).map(|w| (w[0], w[1])))
        .collect();

    let mut placed = Vec::with_capacity(shapes.len());
    // Fixed labels first, so that automatic ones avoid them.
    for &(node, shape) in &shapes {
        if let Some(dir) = direction(node.label(net)) {
            placed.push(Label {
                node,
                rect: rect_for(shape, dir, size_of(node)),
                direction: dir,
            });
        }
    }
    for &(node, shape) in &shapes {
        if node.label(net) == LabelPosition::Auto
            && let Some(label) = best(node, shape, size_of(node), &shapes, &segments, &placed)
        {
            placed.push(label);
        }
    }
    // A label placed later may have had to cover an earlier one, which can still make way.
    for _ in 0..2 {
        for &(node, shape) in &shapes {
            if node.label(net) != LabelPosition::Auto {
                continue;
            }
            let Some(i) = placed.iter().position(|l| l.node == node) else {
                continue;
            };
            let old = placed.swap_remove(i);
            let covered = cost(old.rect, node, &shapes, &segments, &placed);
            let new = (covered > 0)
                .then(|| best(node, shape, old.rect.size(), &shapes, &segments, &placed))
                .flatten()
                .filter(|l| cost(l.rect, node, &shapes, &segments, &placed) < covered);
            placed.push(new.unwrap_or(old));
        }
    }
    placed
}

/// The least covered label of `node`; of equal ones, the first of [`AUTO_ORDER`].
fn best(
    node: Node,
    shape: NodeShape,
    size: Vec2,
    shapes: &[(Node, NodeShape)],
    segments: &[(Pos2, Pos2)],
    placed: &[Label],
) -> Option<Label> {
    (AUTO_ORDER.into_iter().filter_map(direction))
        .map(|direction| Label {
            node,
            rect: rect_for(shape, direction, size),
            direction,
        })
        .min_by_key(|l| cost(l.rect, node, shapes, segments, placed))
}

/// How badly a label at `rect` is covered: arcs through it, other nodes and labels on it.
fn cost(
    rect: Rect,
    own: Node,
    shapes: &[(Node, NodeShape)],
    segments: &[(Pos2, Pos2)],
    placed: &[Label],
) -> u32 {
    let clear = rect.expand(ARC_CLEARANCE);
    let arcs = segments
        .iter()
        .filter(|(a, b)| geometry::segment_hits_rect(*a, *b, clear))
        .count();
    let nodes = shapes
        .iter()
        .filter(|(node, shape)| *node != own && shape.hits_rect(rect))
        .count();
    let labels = placed.iter().filter(|l| l.rect.intersects(rect)).count();
    u32::try_from(arcs * 3 + nodes * 5 + labels * 4).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{add_place, add_transition, arc_paths, connect};

    const SIZE: Vec2 = Vec2::new(16.0, 14.0);

    fn label_of(labels: &[Label], node: Node) -> Label {
        *labels.iter().find(|l| l.node == node).unwrap()
    }

    #[test]
    fn free_node_gets_its_label_below() {
        let mut net = Net::new("n");
        let p = add_place(&mut net, Pos2::ZERO);
        let labels = place(&net, &arc_paths(&net), |_| SIZE);
        assert_eq!(label_of(&labels, p).direction, Vec2::new(0.0, 1.0));
    }

    #[test]
    fn label_moves_off_arcs_below() {
        // T1 has arcs to the left, right and below: its label goes above.
        let mut net = Net::new("n");
        let t = add_transition(&mut net, Pos2::ZERO);
        let left = add_place(&mut net, Pos2::new(-120.0, 0.0));
        let right = add_place(&mut net, Pos2::new(120.0, 0.0));
        let below = add_place(&mut net, Pos2::new(0.0, 120.0));
        connect(&mut net, left, t, "standard");
        connect(&mut net, t, right, "standard");
        connect(&mut net, below, t, "standard");
        connect(&mut net, t, below, "standard");

        let labels = place(&net, &arc_paths(&net), |_| SIZE);
        let label = label_of(&labels, t);
        assert_eq!(label.direction, Vec2::new(0.0, -1.0));
        assert!(label.rect.max.y < 0.0);
    }

    #[test]
    fn arcs_along_the_edge_of_a_label_count_as_covering_it() {
        // Arcs both ways to a transition on the right run just along the top and bottom of a
        // label there; above and below are taken by other arcs. The label goes left.
        let mut net = Net::new("n");
        let p = add_place(&mut net, Pos2::ZERO);
        let right = add_transition(&mut net, Pos2::new(120.0, 0.0));
        connect(&mut net, p, right, "standard");
        connect(&mut net, right, p, "standard");
        for y in [-120.0, 120.0] {
            let t = add_transition(&mut net, Pos2::new(0.0, y));
            connect(&mut net, p, t, "standard");
        }
        let paths = arc_paths(&net);
        let pair: Vec<f32> = paths[..2].iter().map(|a| a.points[0].y.abs()).collect();
        assert!(
            pair.iter().all(|y| (y - SIZE.y / 2.0).abs() < 0.5),
            "the arcs should run along the label's edges: {pair:?}"
        );

        let labels = place(&net, &paths, |_| SIZE);
        assert_eq!(label_of(&labels, p).direction, Vec2::new(-1.0, 0.0));
    }

    #[test]
    fn fixed_direction_is_kept() {
        let mut net = Net::new("n");
        let p = add_place(&mut net, Pos2::ZERO);
        p.set_label(&mut net, LabelPosition::NorthWest);
        let labels = place(&net, &arc_paths(&net), |_| SIZE);
        let label = label_of(&labels, p);
        assert_eq!(label.direction, Vec2::new(-1.0, -1.0));
        assert!(label.rect.max.x < 0.0 && label.rect.max.y < 0.0);
    }

    #[test]
    fn a_label_makes_way_for_one_placed_after_it() {
        // Arcs leave the place left, up on both sides and straight down: its name goes below
        // right first, where the transition's name, below it, then comes too.
        let mut net = Net::new("labels");
        let p = add_place(&mut net, Pos2::ZERO);
        let t = add_transition(&mut net, Pos2::new(70.0, 0.0));
        for (x, y) in [(-140.0, 0.0), (-70.0, -80.0), (70.0, -80.0), (0.0, 120.0)] {
            let other = add_transition(&mut net, Pos2::new(x, y));
            connect(&mut net, p, other, "standard");
        }
        // Other places on every side of the transition but below.
        for (x, y) in [
            (24.0, -35.0),
            (70.0, -35.0),
            (116.0, -35.0),
            (110.0, 0.0),
            (135.0, 35.0),
        ] {
            add_place(&mut net, Pos2::new(x, y));
        }
        let size = |n: Node| match n {
            _ if n == p => Vec2::new(44.0, 12.0),
            _ if n == t => Vec2::new(74.0, 24.0),
            _ => Vec2::splat(1.0),
        };
        let labels = place(&net, &arc_paths(&net), size);
        let of = |n: Node| label_of(&labels, n).rect;
        assert!(!of(p).intersects(of(t)), "{:?} {:?}", of(p), of(t));
    }
}
