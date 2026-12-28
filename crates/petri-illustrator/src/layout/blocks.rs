//! The blocks of the folded view and their places in a layout.

use super::layered::{components, layered};
use super::{Block, arrange_nodes, outermost, snap};
use crate::diagram;
use crate::diagram::Node;
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Direction, Net, ObjectId, PlaceId};
use std::collections::{HashMap, HashSet};

/// Space between blocks (objects, or parts not linked to each other): room for frames and
/// their titles.
const BLOCK_GAP: f32 = 120.0;

/// Arranges the boxes of the folded view, and the nodes in no object, along the flow: in columns,
/// boxes side by side in line. What is inside the objects stays as it is.
pub(super) fn arrange_folded(net: &mut Net, nodes: &[Node]) -> bool {
    let whole = nodes.is_empty();
    let chosen = |n: &Node, o: Option<ObjectId>| {
        whole
            || nodes
                .iter()
                .any(|m| m == n || (o.is_some() && m.object(net).map(|x| outermost(net, x)) == o))
    };
    let mut blocks: Vec<Block> = Vec::new();
    let mut loose: Vec<Node> = Vec::new();
    for (o, nodes, rect) in crate::views::frames_and_nodes(net) {
        if !nodes.iter().any(|n| chosen(n, o)) {
            continue;
        }
        if o.is_some() {
            let at = nodes.iter().map(|&n| (n, n.position(net))).collect();
            blocks.push(Block { nodes, at, rect });
        } else {
            loose.extend(nodes);
        }
    }
    let index: HashMap<Node, usize> = loose.iter().enumerate().map(|(i, &n)| (n, i)).collect();
    let joined: Vec<(usize, usize)> = (net.arcs.iter())
        .filter_map(|a| {
            let p = index.get(&Node::Place(a.place))?;
            Some((*p, *index.get(&Node::Transition(a.transition))?))
        })
        .collect();
    for part in components(loose.len(), &joined) {
        let part: Vec<Node> = part.into_iter().map(|i| loose[i]).collect();
        let at = arrange_nodes(net, &part);
        let mut rect = Rect::NOTHING;
        for (n, &p) in &at {
            rect = rect.union(n.shape(net).bounds().translate(p - n.position(net)));
        }
        blocks.push(Block {
            nodes: part,
            at,
            rect,
        });
    }
    if blocks.is_empty() {
        return false;
    }

    let edges = block_edges(net, &blocks);
    let roots = block_roots(net, &blocks);
    let mut middles = vec![Pos2::ZERO; blocks.len()];
    let mut top = 0.0_f32;
    for part in components(blocks.len(), &edges) {
        let local: HashMap<usize, usize> = part.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        let part_edges: Vec<(usize, usize)> = (edges.iter())
            .filter_map(|(u, v)| Some((*local.get(u)?, *local.get(v)?)))
            .collect();
        let part_roots: Vec<usize> = roots.iter().filter_map(|r| local.get(r).copied()).collect();
        let placed = layered(part.len(), &part_edges, &[], &part_roots, &[]);
        let sizes: Vec<Vec2> = part.iter().map(|&b| blocks[b].rect.size()).collect();
        let at = crate::view_layouts::in_columns(&placed, &sizes);
        let highest = (at.iter().zip(&sizes))
            .map(|(p, s)| p.y - s.y / 2.0)
            .fold(f32::INFINITY, f32::min);
        let lowest = (at.iter().zip(&sizes))
            .map(|(p, s)| p.y + s.y / 2.0)
            .fold(f32::NEG_INFINITY, f32::max);
        for (&b, p) in part.iter().zip(at) {
            middles[b] = p + Vec2::new(0.0, snap(top - highest));
        }
        top = snap(top + lowest - highest + BLOCK_GAP);
    }

    // The top-left corner stays where it was; of the whole drawing it goes right and below of the
    // origin, where boxes round to the grid all one way (see [`diagram::frames`]).
    let mut now = Rect::NOTHING;
    let mut then = Rect::NOTHING;
    for ((block, &middle), rect) in blocks.iter().zip(&middles).zip(block_rects(net, &blocks)) {
        now = now.union(rect);
        then = then.union(Rect::from_center_size(middle, block.rect.size()));
    }
    let grid = Vec2::splat(diagram::FRAME_GRID);
    let start = if whole {
        now.min.to_vec2().max(grid)
    } else {
        now.min.to_vec2()
    };
    let shift = start - then.min.to_vec2();
    // Down to the grid: a box lies up to half a square further on than its middle was put, and
    // must not go on by that every time.
    let shift = (shift / grid).floor() * grid;

    let before = net.clone();
    let apart = |net: &Net, a: &petri_core::Arc| {
        Node::Place(a.place).position(net) - Node::Transition(a.transition).position(net)
    };
    for block in &blocks {
        for &n in &block.nodes {
            n.set_position(net, block.at[&n]);
        }
    }
    let moved: HashSet<Node> = blocks
        .iter()
        .flat_map(|b| b.nodes.iter().copied())
        .collect();
    // Ways made by hand for the old places.
    for (a, b) in diagram::links(&before) {
        if moved.contains(&Node::Place(a)) || moved.contains(&Node::Place(b)) {
            net.places[a.0 as usize].line.folded = petri_core::Route::default();
        }
    }
    for i in 0..net.arcs.len() {
        if (apart(net, &net.arcs[i]) - apart(&before, &before.arcs[i])).length() > 0.01 {
            net.arcs[i].bends.clear(petri_core::View::Objects);
        }
    }
    // Boxes change size as their ports change sides, and round to the grid.
    for _ in 0..3 {
        let rects = block_rects(net, &blocks);
        for ((block, rect), &middle) in blocks.iter().zip(rects).zip(&middles) {
            let by = (middle + shift - rect.center()) / grid;
            let by = (by + Vec2::splat(0.5)).floor() * grid;
            for &n in &block.nodes {
                let at = n.position(net) + by;
                n.set_position(net, at);
            }
        }
    }
    *net != before
}

/// What each of the blocks takes in the view shown.
fn block_rects(net: &Net, blocks: &[Block]) -> Vec<Rect> {
    let mut of: HashMap<Node, Rect> = HashMap::new();
    for (_, nodes, rect) in crate::views::frames_and_nodes(net) {
        of.extend(nodes.into_iter().map(|n| (n, rect)));
    }
    (blocks.iter())
        .map(|b| {
            (b.nodes.iter())
                .filter_map(|n| of.get(n))
                .fold(Rect::NOTHING, |all, rect| all.union(*rect))
        })
        .collect()
}

/// The flow between the blocks through shared places: (from, to).
fn block_edges(net: &Net, blocks: &[Block]) -> Vec<(usize, usize)> {
    let block_of: HashMap<Node, usize> = blocks
        .iter()
        .enumerate()
        .flat_map(|(b, block)| block.nodes.iter().map(move |&n| (n, b)))
        .collect();
    // For every place (a reference counts as the place it stands for): the blocks putting
    // tokens there and those taking them. Reading a place sets no direction.
    let mut producers: HashMap<PlaceId, HashSet<usize>> = HashMap::new();
    let mut consumers: HashMap<PlaceId, HashSet<usize>> = HashMap::new();
    for arc in &net.arcs {
        let Some(&b) = block_of.get(&Node::Place(arc.place)) else {
            continue;
        };
        let place = net.resolve(arc.place);
        let side = match arc.direction {
            Direction::Output => &mut producers,
            Direction::Input if arc.kind == "standard" => &mut consumers,
            Direction::Input => continue,
        };
        side.entry(place).or_default().insert(b);
    }
    let mut edges: Vec<(usize, usize)> = Vec::new();
    for (place, from) in &producers {
        for &a in from {
            for &b in consumers.get(place).into_iter().flatten() {
                if a != b {
                    edges.push((a, b));
                }
            }
        }
    }
    // A place shared without a flow either way still keeps its blocks together: the owner first.
    for (r, target) in diagram::links(net) {
        if let (Some(&a), Some(&b)) = (
            block_of.get(&Node::Place(target)),
            block_of.get(&Node::Place(r)),
        ) && a != b
            && !edges.contains(&(a, b))
            && !edges.contains(&(b, a))
        {
            edges.push((a, b));
        }
    }
    edges.sort_unstable();
    edges.dedup();
    edges
}

/// The blocks with tokens, where the flow starts.
fn block_roots(net: &Net, blocks: &[Block]) -> Vec<usize> {
    (0..blocks.len())
        .filter(|&b| {
            blocks[b].nodes.iter().any(|n| match n {
                Node::Place(p) => net.places[p.0 as usize].initial_tokens > 0,
                Node::Transition(_) => false,
            })
        })
        .collect()
}

/// Offsets of the blocks: laid out in columns along the flow through shared places.
pub(super) fn arrange_blocks(net: &Net, blocks: &[Block]) -> Vec<Vec2> {
    if blocks.len() == 1 {
        return vec![Vec2::ZERO];
    }
    let edges = block_edges(net, blocks);

    // Columns and their order from the layered layout of the blocks; then packed by size.
    let roots = block_roots(net, blocks);
    let mut offsets = vec![Vec2::ZERO; blocks.len()];
    let mut top = 0.0_f32;
    for part in components(blocks.len(), &edges) {
        let local: HashMap<usize, usize> = part.iter().enumerate().map(|(i, &v)| (v, i)).collect();
        let part_edges: Vec<(usize, usize)> = edges
            .iter()
            .filter_map(|(u, v)| Some((*local.get(u)?, *local.get(v)?)))
            .collect();
        let part_roots: Vec<usize> = roots.iter().filter_map(|r| local.get(r).copied()).collect();
        let placed = layered(part.len(), &part_edges, &[], &part_roots, &[]);
        let width = placed.iter().map(|p| p.0).max().unwrap_or(0) + 1;
        let mut x = vec![0.0_f32; width + 1];
        for c in 0..width {
            let widest = part
                .iter()
                .zip(&placed)
                .filter(|(_, p)| p.0 == c)
                .map(|(&b, _)| blocks[b].rect.width())
                .fold(0.0, f32::max);
            x[c + 1] = x[c] + widest + BLOCK_GAP;
        }
        // Each column stacked in its order, centred on the middle of the tallest.
        let mut heights = vec![0.0_f32; width];
        let mut in_column: Vec<Vec<(f32, usize)>> = vec![Vec::new(); width];
        for (&b, &(c, row)) in part.iter().zip(&placed) {
            in_column[c].push((row, b));
            heights[c] += blocks[b].rect.height() + BLOCK_GAP;
        }
        let tallest = heights.iter().copied().fold(0.0, f32::max);
        for (c, column) in in_column.iter_mut().enumerate() {
            column.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut y = top + (tallest - heights[c]) / 2.0;
            for &(_, b) in column.iter() {
                offsets[b] = Vec2::new(snap(x[c]), snap(y));
                y += blocks[b].rect.height() + BLOCK_GAP;
            }
        }
        top = snap(top + tallest);
    }
    offsets
}
