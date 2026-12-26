//! Automatic layout: arranges a net, or part of it, left to right along the flow of tokens.
//!
//! Nodes are laid out in layers (a Sugiyama-style layered layout): cycles are broken by turning
//! back the arcs that close them, every node goes to a column after the nodes feeding it, long
//! arcs get hidden waypoints so that nodes keep out of their way, the order within each column
//! is chosen to cross few arcs, and each node is moved level with its neighbours.
//!
//! Petri objects are laid out as blocks: the nodes of each object among themselves (an instance
//! of a template keeps its template's shape), then the blocks in the same way along the flow
//! between them through shared places. What is laid out keeps its top-left corner, on the grid.

mod blocks;
mod layered;

#[cfg(test)]
mod tests;

use crate::diagram;
use crate::diagram::Node;
use blocks::{arrange_blocks, arrange_folded};
use eframe::egui::{Pos2, Rect, Vec2};
use layered::{components, layered};
use petri_core::{Direction, Net, ObjectId, View};
use std::collections::{HashMap, HashSet};

/// Space between columns, in diagram units.
const COLUMN: f32 = 120.0;

/// Space between nodes of a column: room for a node and the lines of its label.
const ROW: f32 = 120.0;

/// The grid nodes are put on.
const GRID: f32 = 20.0;

fn snap(x: f32) -> f32 {
    (x / GRID).round() * GRID
}

/// Positions for `nodes` (relative, top-left near 0), laid out by the arcs among them; parts
/// not joined by arcs are stacked one under another.
fn arrange_nodes(net: &Net, nodes: &[Node]) -> HashMap<Node, Pos2> {
    let index: HashMap<Node, usize> = nodes.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    let mut sides = side_places(net, &index);
    // Arcs that move tokens set the flow; the others only read a place.
    let mut edges = Vec::new();
    let mut soft = Vec::new();
    for arc in &net.arcs {
        let (p, t) = (Node::Place(arc.place), Node::Transition(arc.transition));
        if let (Some(&p), Some(&t)) = (index.get(&p), index.get(&t)) {
            if sides.contains_key(&p) {
                continue;
            }
            match arc.direction {
                Direction::Input if arc.kind == "standard" => edges.push((p, t)),
                Direction::Input => soft.push((p, t)),
                Direction::Output => edges.push((t, p)),
            }
        }
    }
    // The flow starts where the tokens are.
    let roots: Vec<usize> = nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| match n {
            Node::Place(p) => net.places[p.0 as usize].initial_tokens > 0,
            Node::Transition(_) => false,
        })
        .map(|(i, _)| i)
        .collect();

    // Resources of transitions in the middle of the flow go under them.
    let mut under: Vec<(usize, Vec<usize>)> = Vec::new();
    let mut room = vec![0.0_f32; nodes.len()];
    for (&p, side) in sides.iter().filter(|(_, side)| side.dx == 0) {
        room[side.transition] += 1.0;
        match under.iter_mut().find(|(t, _)| *t == side.transition) {
            Some((_, own)) => own.push(p),
            None => under.push((side.transition, vec![p])),
        }
    }

    let mut out = HashMap::new();
    let mut top = 0.0_f32;
    let joined: Vec<(usize, usize)> = edges.iter().chain(&soft).copied().collect();
    for part in components(nodes.len(), &joined) {
        if part.len() == 1 && sides.contains_key(&part[0]) {
            continue;
        }
        let local: HashMap<usize, usize> = part.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        let within = |list: &[(usize, usize)]| -> Vec<(usize, usize)> {
            list.iter()
                .filter_map(|(u, v)| Some((*local.get(u)?, *local.get(v)?)))
                .collect()
        };
        let part_roots: Vec<usize> = roots.iter().filter_map(|r| local.get(r).copied()).collect();
        let part_room: Vec<f32> = part.iter().map(|&v| room[v]).collect();
        let placed = layered(
            part.len(),
            &within(&edges),
            &within(&soft),
            &part_roots,
            &part_room,
        );
        let lowest = placed.iter().map(|p| p.1).fold(f32::INFINITY, f32::min);
        let highest = (placed.iter().zip(&part_room))
            .map(|(p, room)| p.1 + room)
            .fold(f32::NEG_INFINITY, f32::max);
        for (&v, &(column, row)) in part.iter().zip(&placed) {
            #[allow(clippy::cast_precision_loss)]
            let x = column as f32 * COLUMN;
            out.insert(nodes[v], Pos2::new(x, snap(top + (row - lowest) * ROW)));
        }
        top = snap(top + (highest - lowest) * ROW + ROW);
    }
    for (t, mut own) in under {
        own.sort_unstable();
        let Some(&at) = out.get(&nodes[t]) else {
            continue;
        };
        for (k, p) in own.into_iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let down = ROW * (k + 1) as f32;
            out.insert(nodes[p], at + Vec2::new(0.0, down));
        }
    }
    sides.retain(|_, side| side.dx != 0);
    // Side places beside their transitions; a second one on the same side goes below the first,
    // a third above, and so on.
    let mut taken: HashMap<(Node, i8), usize> = HashMap::new();
    let mut sides: Vec<(usize, Side)> = sides.into_iter().collect();
    sides.sort_unstable_by_key(|&(p, _)| p);
    for (p, side) in sides {
        let transition = nodes[side.transition];
        let Some(&at) = out.get(&transition) else {
            continue;
        };
        let k = taken.entry((transition, side.dx)).or_insert(0);
        #[allow(clippy::cast_precision_loss)]
        let step = (*k).div_ceil(2) as f32 * if *k % 2 == 1 { 1.0 } else { -1.0 };
        *k += 1;
        out.insert(
            nodes[p],
            Pos2::new(at.x + f32::from(side.dx) * COLUMN, at.y + step * ROW),
        );
    }
    out
}

/// A place that only loops with one transition (takes from it and gives back, as a resource, a
/// counter or a source does), to go beside that transition rather than into the flow.
#[derive(Debug, Clone, Copy)]
struct Side {
    /// The transition, as an index into the nodes laid out.
    transition: usize,
    /// Right of it (1), where the flow ends there, left (-1), where it starts there, or under it
    /// (0), in the middle of the flow.
    dx: i8,
}

/// The side places among the nodes laid out (by index): a place whose arcs all join one
/// transition, at least one each way, where that transition takes nothing else (the place is
/// the start of the flow: left of it), gives nothing else (its end: right of it), or does both
/// (its middle: under it).
fn side_places(net: &Net, index: &HashMap<Node, usize>) -> HashMap<usize, Side> {
    let mut sides = HashMap::new();
    let stood_for = diagram::stood_for(net);
    for (i, place) in net.places.iter().enumerate() {
        let id = diagram::place_id(i);
        let Some(&p) = index.get(&Node::Place(id)) else {
            continue;
        };
        let arcs: Vec<&petri_core::Arc> = net.arcs.iter().filter(|a| a.place == id).collect();
        let Some(first) = arcs.first() else {
            continue;
        };
        let t = first.transition;
        let both_ways = arcs.iter().any(|a| a.direction == Direction::Input)
            && arcs.iter().any(|a| a.direction == Direction::Output);
        if place.reference.is_some()
            || !both_ways
            || arcs.iter().any(|a| a.transition != t)
            || stood_for.contains(&id)
        {
            continue;
        }
        let Some(&transition) = index.get(&Node::Transition(t)) else {
            continue;
        };
        let others = |direction: Direction| {
            net.arcs.iter().any(|a| {
                a.transition == t
                    && a.place != id
                    && a.direction == direction
                    // Reading a place is not of the flow.
                    && (direction == Direction::Output || a.kind == "standard")
                    && index.contains_key(&Node::Place(a.place))
            })
        };
        let dx = match (others(Direction::Input), others(Direction::Output)) {
            // Nothing else around it: the two stay in the flow, as a pair.
            (false, false) => continue,
            (true, false) => 1,
            (false, true) => -1,
            (true, true) => 0,
        };
        sides.insert(p, Side { transition, dx });
    }
    sides
}

/// A part laid out as a whole: an object, or nodes outside objects joined by arcs.
struct Block {
    nodes: Vec<Node>,
    /// Positions relative to the block's top-left node centre.
    at: HashMap<Node, Pos2>,
    /// The space it takes around those positions.
    rect: Rect,
}

impl Block {
    fn new(net: &Net, nodes: Vec<Node>, rigid: bool) -> Self {
        let at = if rigid {
            nodes.iter().map(|&n| (n, n.position(net))).collect()
        } else {
            arrange_nodes(net, &nodes)
        };
        let mut rect = Rect::NOTHING;
        for (&n, &p) in &at {
            let mut shape = n.shape(net).bounds();
            shape = shape.translate(p - n.position(net));
            rect = rect.union(shape);
        }
        // Room for labels below.
        rect.max.y += 30.0;
        Self { nodes, at, rect }.normalized()
    }

    /// With room around it for an object's frame and title.
    fn framed(mut self) -> Self {
        self.rect = self.rect.expand(30.0);
        self.rect.min.y -= 20.0;
        self.normalized()
    }

    /// With its space starting at the origin.
    fn normalized(mut self) -> Self {
        let origin = self.rect.min.to_vec2();
        for p in self.at.values_mut() {
            *p -= origin;
        }
        self.rect = self.rect.translate(-origin);
        self
    }

    /// `blocks` put together at `offsets`.
    fn joined(blocks: Vec<Self>, offsets: &[Vec2]) -> Self {
        let mut joined = Self {
            nodes: Vec::new(),
            at: HashMap::new(),
            rect: Rect::NOTHING,
        };
        for (block, &offset) in blocks.into_iter().zip(offsets) {
            joined.rect = joined.rect.union(block.rect.translate(offset));
            joined
                .at
                .extend(block.at.into_iter().map(|(n, p)| (n, p + offset)));
            joined.nodes.extend(block.nodes);
        }
        joined.normalized()
    }
}

/// The chosen nodes in `scope` (an object, or the whole net) laid out: the objects directly in it
/// as blocks, each laid out the same way inside, and its own nodes, all by the flow between them.
/// `None` when none of them is chosen.
fn level(net: &Net, scope: Option<ObjectId>, chosen: &HashSet<Node>) -> Option<Block> {
    let mut blocks: Vec<Block> = Vec::new();
    for o in net.children(scope) {
        let block = if net.objects[o.0 as usize].template.is_some() {
            // An instance keeps its template's shape.
            let within: Vec<Node> = diagram::nodes_within(net, o)
                .into_iter()
                .filter(|n| chosen.contains(n))
                .collect();
            (!within.is_empty()).then(|| Block::new(net, within, true))
        } else {
            level(net, Some(o), chosen)
        };
        blocks.extend(block.map(Block::framed));
    }
    let own: Vec<Node> = diagram::nodes(net)
        .filter(|n| chosen.contains(n) && n.object(net) == scope)
        .collect();
    if !own.is_empty() {
        if blocks.is_empty() {
            blocks.push(Block::new(net, own, false));
        } else {
            // Beside objects, the own nodes in parts of their own, so that the parts take their
            // places along the flow.
            let index: HashMap<Node, usize> =
                own.iter().enumerate().map(|(i, &n)| (n, i)).collect();
            let edges: Vec<(usize, usize)> = net
                .arcs
                .iter()
                .filter_map(|a| {
                    Some((
                        *index.get(&Node::Place(a.place))?,
                        *index.get(&Node::Transition(a.transition))?,
                    ))
                })
                .collect();
            for part in components(own.len(), &edges) {
                let nodes = part.into_iter().map(|i| own[i]).collect();
                blocks.push(Block::new(net, nodes, false));
            }
        }
    }
    match blocks.len() {
        0 => None,
        1 => blocks.pop(),
        _ => {
            let offsets = arrange_blocks(net, &blocks);
            Some(Block::joined(blocks, &offsets))
        }
    }
}

/// The object at the top level that `o` lies in, or `o` itself.
fn outermost(net: &Net, o: ObjectId) -> ObjectId {
    net.ancestors(o).last().copied().unwrap_or(o)
}

/// Arranges `nodes` (all of the net when empty), and returns whether anything moved. Objects
/// with a member among them are arranged whole.
pub(crate) fn arrange(net: &mut Net, nodes: &[Node]) -> bool {
    if net.view == View::Folded {
        return arrange_folded(net, nodes);
    }
    // The view of the net shows no objects: there it is laid out as a net without them.
    let plain = (net.view == View::Net).then(|| without_objects(net));
    let source = plain.as_ref().unwrap_or(net);
    let all: Vec<Node> = diagram::nodes(net).filter(|n| n.visible(net)).collect();
    let chosen: HashSet<Node> = if nodes.is_empty() {
        all.iter().copied().collect()
    } else {
        let objects: HashSet<ObjectId> = nodes
            .iter()
            .filter_map(|n| n.object(source))
            .map(|o| outermost(source, o))
            .collect();
        all.iter()
            .copied()
            .filter(|n| {
                nodes.contains(n)
                    || n.object(source)
                        .is_some_and(|o| objects.contains(&outermost(source, o)))
            })
            .collect()
    };
    if chosen.is_empty() {
        return false;
    }
    let mut before = Rect::NOTHING;
    for &n in &chosen {
        before.extend_with(n.position(net));
    }

    let Some(block) = level(source, None, &chosen) else {
        return false;
    };
    let mut after = Rect::NOTHING;
    for p in block.at.values() {
        after.extend_with(*p);
    }
    // Keep the top-left corner where it was, on the grid.
    let shift = Vec2::new(
        snap(before.min.x - after.min.x),
        snap(before.min.y - after.min.y),
    );
    let apart = |net: &Net, a: &petri_core::Arc| {
        Node::Place(net.resolve(a.place)).position(net)
            - Node::Transition(a.transition).position(net)
    };
    let before: Vec<Vec2> = net.arcs.iter().map(|a| apart(net, a)).collect();
    let mut moved = false;
    for &n in &block.nodes {
        let p = block.at[&n] + shift;
        let p = Pos2::new(snap(p.x), snap(p.y));
        if p != n.position(net) {
            n.set_position(net, p);
            moved = true;
        }
    }
    crate::views::follow_references(net);
    if moved {
        // Bends made for the old places of the ends.
        crate::links::straighten(net, &block.nodes);
        let view = net.view;
        for (i, before) in before.into_iter().enumerate() {
            let arc = &net.arcs[i];
            // An arc that moved as a whole keeps its shape.
            if !arc.bends.get(view).is_empty() && (apart(net, arc) - before).length() > 0.01 {
                net.arcs[i].bends.get_mut(view).clear();
            }
        }
    }
    moved
}

/// `net` as its view of the net draws it: arcs of reference places at the places these stand for,
/// and no objects.
fn without_objects(net: &Net) -> Net {
    let mut plain = net.clone();
    for (arc, own) in plain.arcs.iter_mut().zip(&net.arcs) {
        arc.place = net.resolve(own.place);
    }
    for p in &mut plain.places {
        p.object = None;
        p.reference = None;
    }
    for t in &mut plain.transitions {
        t.object = None;
    }
    plain.objects.clear();
    plain
}
