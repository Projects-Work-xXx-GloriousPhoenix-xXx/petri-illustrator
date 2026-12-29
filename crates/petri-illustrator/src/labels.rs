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

/// A node with an automatic label: where that may go, and what lies near all these places.
struct Automatic {
    node: Node,
    /// Each with how badly arcs and other nodes cover it.
    candidates: Vec<(Label, usize)>,
    /// All the candidates lie in it.
    around: Rect,
}

/// A node as its label is placed beside it: its shape, the side chosen and the size of the label.
type Labelled = (Node, NodeShape, LabelPosition, Vec2);

/// The labels as last placed, and what for: while nothing has moved, they stay.
#[derive(Debug, Default)]
pub(crate) struct Kept {
    nodes: Vec<Labelled>,
    segments: Vec<(Pos2, Pos2)>,
    labels: Vec<Label>,
}

impl Kept {
    /// Places the labels of all nodes. `size_of` gives each label's size in diagram units.
    pub(crate) fn place(
        &mut self,
        net: &Net,
        paths: &[ArcPath],
        size_of: impl Fn(Node) -> Vec2,
    ) -> Vec<Label> {
        let (nodes, segments) = surroundings(net, paths, size_of);
        if self.nodes != nodes || self.segments != segments {
            // Only what is near can be under a label: this is done for every frame of a drag, of
            // large nets too.
            self.labels = place_among(&nodes, &segments, |around| around);
            (self.nodes, self.segments) = (nodes, segments);
        }
        self.labels.clone()
    }
}

/// What the places of labels depend on: the nodes, and the pieces of arcs.
fn surroundings(
    net: &Net,
    paths: &[ArcPath],
    size_of: impl Fn(Node) -> Vec2,
) -> (Vec<Labelled>, Vec<(Pos2, Pos2)>) {
    let nodes = diagram::nodes(net)
        .filter(|n| n.visible(net))
        .map(|n| (n, n.shape(net), n.label(net), size_of(n)))
        .collect();
    let segments = (paths.iter())
        .flat_map(|p| p.points.windows(2).map(|w| (w[0], w[1])))
        .collect();
    (nodes, segments)
}

/// Places the labels of `nodes`, each among what `seen` of its surroundings touches.
fn place_among(
    nodes: &[Labelled],
    segments: &[(Pos2, Pos2)],
    seen: impl Fn(Rect) -> Rect,
) -> Vec<Label> {
    // Each with its box, a little larger so that a touch counts.
    let shapes: Vec<(Node, NodeShape, Rect)> = (nodes.iter())
        .map(|&(n, shape, _, _)| (n, shape, box_of(shape).expand(1.0)))
        .collect();
    let segments: Vec<((Pos2, Pos2), Rect)> = (segments.iter())
        .map(|&(a, b)| ((a, b), Rect::from_two_pos(a, b).expand(1.0)))
        .collect();

    let mut placed = Vec::with_capacity(shapes.len());
    let mut automatic = Vec::new();
    for &(node, shape, chosen, size) in nodes {
        let towards = |direction| Label {
            node,
            rect: rect_for(shape, direction, size),
            direction,
        };
        // Fixed labels first, so that automatic ones avoid them.
        if let Some(direction) = direction(chosen) {
            placed.push(towards(direction));
            continue;
        }
        let candidates: Vec<Label> = (AUTO_ORDER.into_iter())
            .filter_map(direction)
            .map(towards)
            .collect();
        let around = (candidates.iter()).fold(Rect::NOTHING, |all, l| all.union(l.rect));
        let around = seen(around.expand(ARC_CLEARANCE));
        let near_segments: Vec<(Pos2, Pos2)> = (segments.iter())
            .filter(|(_, own)| own.intersects(around))
            .map(|&(segment, _)| segment)
            .collect();
        let near_shapes: Vec<NodeShape> = (shapes.iter())
            .filter(|(other, _, own)| *other != node && own.intersects(around))
            .map(|&(_, shape, _)| shape)
            .collect();
        // The labels round it are what changes below; the rest is counted once.
        let covered = |label: Label| {
            let clear = label.rect.expand(ARC_CLEARANCE);
            let arcs = (near_segments.iter())
                .filter(|(a, b)| geometry::segment_hits_rect(*a, *b, clear))
                .count();
            let nodes = (near_shapes.iter())
                .filter(|shape| shape.hits_rect(label.rect))
                .count();
            (label, arcs * 3 + nodes * 5)
        };
        automatic.push(Automatic {
            node,
            candidates: candidates.into_iter().map(covered).collect(),
            around,
        });
    }
    for label in &automatic {
        placed.extend(label.best(&label.near(&placed)).map(|(label, _)| label));
    }
    // A label placed later may have had to cover an earlier one, which can still make way.
    for _ in 0..2 {
        for label in &automatic {
            let Some(i) = placed.iter().position(|l| l.node == label.node) else {
                continue;
            };
            let old = placed.swap_remove(i);
            let near = label.near(&placed);
            let was = (label.candidates.iter()).find(|(l, _)| l.direction == old.direction);
            let covered = was.map_or(0, |c| cost(c, &near));
            let new = (covered > 0)
                .then(|| label.best(&near))
                .flatten()
                .filter(|(_, cost)| *cost < covered);
            placed.push(new.map_or(old, |(label, _)| label));
        }
    }
    placed
}

/// The box round `shape`.
fn box_of(shape: NodeShape) -> Rect {
    match shape {
        NodeShape::Circle { center, radius } => {
            Rect::from_center_size(center, Vec2::splat(2.0 * radius))
        }
        NodeShape::Box { center, half } => Rect::from_center_size(center, 2.0 * half),
    }
}

impl Automatic {
    /// The labels of `placed` near this one.
    fn near(&self, placed: &[Label]) -> Vec<Rect> {
        (placed.iter())
            .map(|l| l.rect)
            .filter(|rect| rect.intersects(self.around))
            .collect()
    }

    /// The least covered place among `labels`, and how badly it is covered; of equal ones, the
    /// first of [`AUTO_ORDER`].
    fn best(&self, labels: &[Rect]) -> Option<(Label, usize)> {
        (self.candidates.iter())
            .map(|c| (c.0, cost(c, labels)))
            .min_by_key(|(_, cost)| *cost)
    }
}

/// How badly a candidate is covered, the `labels` round it counted too.
fn cost((label, covered): &(Label, usize), labels: &[Rect]) -> usize {
    let labels = (labels.iter()).filter(|l| l.intersects(label.rect));
    covered + labels.count() * 4
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{add_place, add_transition, arc_paths, connect};

    const SIZE: Vec2 = Vec2::new(16.0, 14.0);

    fn place(net: &Net, paths: &[ArcPath], size_of: impl Fn(Node) -> Vec2) -> Vec<Label> {
        Kept::default().place(net, paths, size_of)
    }

    #[test]
    fn labels_kept_follow_every_change() {
        let mut net = Net::new("n");
        let p = add_place(&mut net, Pos2::ZERO);
        let t = add_transition(&mut net, Pos2::new(0.0, 120.0));
        let mut kept = Kept::default();
        let mut check = |net: &Net, size: Vec2| {
            let paths = arc_paths(net);
            let of = |labels: Vec<Label>| labels.iter().map(|l| l.rect).collect::<Vec<_>>();
            let now = of(kept.place(net, &paths, |_| size));
            assert_eq!(now, of(place(net, &paths, |_| size)));
            now
        };
        let first = check(&net, SIZE);
        assert_eq!(check(&net, SIZE), first);
        connect(&mut net, p, t, "standard");
        let mut before = check(&net, SIZE);
        assert_ne!(before, first);
        let mut changed = |net: &Net, size: Vec2| {
            let now = check(net, size);
            assert_ne!(now, before);
            before = now;
        };
        t.set_position(&mut net, Pos2::new(90.0, 120.0));
        changed(&net, SIZE);
        t.set_label(&mut net, LabelPosition::NorthWest);
        changed(&net, SIZE);
        changed(&net, 2.0 * SIZE);
    }

    fn label_of(labels: &[Label], node: Node) -> Label {
        *labels.iter().find(|l| l.node == node).unwrap()
    }

    #[test]
    fn looking_only_at_what_is_near_places_them_the_same() {
        let mut net = Net::new("n");
        // Crowded, and in no order.
        let mut seed = 7_u32;
        let mut next = |below: u32| {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            (seed >> 16) % below
        };
        let mut nodes = Vec::new();
        for k in 0..160 {
            #[allow(clippy::cast_precision_loss)]
            let at = Pos2::new(next(1200) as f32, next(900) as f32);
            let node = if k % 2 == 0 {
                add_place(&mut net, at)
            } else {
                add_transition(&mut net, at)
            };
            if k % 9 == 0 {
                node.set_label(&mut net, LabelPosition::East);
            }
            nodes.push(node);
        }
        for _ in 0..260 {
            let (p, t) = (next(80) as usize * 2, next(80) as usize * 2 + 1);
            connect(&mut net, nodes[p], nodes[t], "standard");
        }
        let paths = arc_paths(&net);
        #[allow(clippy::cast_precision_loss)]
        let size = |n: Node| match n {
            Node::Place(p) => Vec2::new(20.0 + (p.0 % 7) as f32 * 9.0, 14.0),
            Node::Transition(t) => Vec2::new(30.0 + (t.0 % 5) as f32 * 11.0, 27.0),
        };
        let of = |labels: Vec<Label>| -> Vec<(Node, Rect)> {
            labels.into_iter().map(|l| (l.node, l.rect)).collect()
        };
        let near = of(place(&net, &paths, size));
        assert_eq!(near.len(), 160);
        assert_eq!(
            near,
            of({
                let (nodes, segments) = surroundings(&net, &paths, size);
                place_among(&nodes, &segments, |_| Rect::EVERYTHING)
            })
        );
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
