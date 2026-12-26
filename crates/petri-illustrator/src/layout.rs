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

use std::collections::{HashMap, HashSet};

use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Direction, Net, ObjectId, PlaceId, View};

use crate::diagram::{self, Node};

/// Space between columns, in diagram units.
const COLUMN: f32 = 120.0;
/// Space between nodes of a column: room for a node and the lines of its label.
const ROW: f32 = 120.0;
/// Space between blocks (objects, or parts not linked to each other): room for frames and
/// their titles.
const BLOCK_GAP: f32 = 120.0;
/// The grid nodes are put on.
const GRID: f32 = 20.0;
/// Rounds of the order and position heuristics.
const SWEEPS: usize = 12;

/// A layered layout of a graph of `n` nodes: for each node its column and its row (rows may be
/// fractional; neighbours in a column are at least 1 apart). `edges` set the columns; `soft`
/// ones (arcs that only read a place) do not, but keep their ends near each other. `roots`
/// start the flow: a cycle through one is cut just before it. `room`: how many rows each node
/// needs free under it (none for those past its end).
fn layered(
    n: usize,
    edges: &[(usize, usize)],
    soft: &[(usize, usize)],
    roots: &[usize],
    room: &[f32],
) -> Vec<(usize, f32)> {
    if n == 0 {
        return Vec::new();
    }
    let dag = acyclic(n, edges, roots);
    let mut columns = columns(n, &dag);
    // A node joined only by soft arcs goes just before what it is read by.
    let hard: HashSet<usize> = dag.iter().flat_map(|&(u, v)| [u, v]).collect();
    for v in 0..n {
        if hard.contains(&v) {
            continue;
        }
        let read_by = soft.iter().filter(|e| e.0 == v).map(|e| columns[e.1]).min();
        let reads = soft.iter().filter(|e| e.1 == v).map(|e| columns[e.0]).max();
        if let Some(c) = read_by {
            columns[v] = c.saturating_sub(1);
        } else if let Some(c) = reads {
            columns[v] = c + 1;
        }
    }
    let mut all = dag.clone();
    for &(u, v) in soft {
        match columns[u].cmp(&columns[v]) {
            std::cmp::Ordering::Less => all.push((u, v)),
            std::cmp::Ordering::Greater => all.push((v, u)),
            std::cmp::Ordering::Equal => {}
        }
    }
    all.sort_unstable();
    all.dedup();

    // Long arcs get a waypoint in every column they pass.
    let mut column = columns.clone();
    let mut links: Vec<(usize, usize)> = Vec::new();
    for &(u, v) in &all {
        let mut from = u;
        for c in column[u] + 1..column[v] {
            column.push(c);
            let w = column.len() - 1;
            links.push((from, w));
            from = w;
        }
        links.push((from, v));
    }
    let total = column.len();
    let mut ins: Vec<Vec<usize>> = vec![Vec::new(); total];
    let mut outs: Vec<Vec<usize>> = vec![Vec::new(); total];
    for &(u, v) in &links {
        outs[u].push(v);
        ins[v].push(u);
    }
    let width = column.iter().max().map_or(0, |m| m + 1);

    // A first order: as the flow reaches the nodes, from the roots.
    let mut order: Vec<Vec<usize>> = vec![Vec::new(); width];
    let mut seen = vec![false; total];
    let mut stack: Vec<usize> = Vec::new();
    let starts: Vec<usize> = (0..total).filter(|&v| ins[v].is_empty()).collect();
    for start in starts.into_iter().chain(0..total) {
        stack.push(start);
        while let Some(v) = stack.pop() {
            if std::mem::replace(&mut seen[v], true) {
                continue;
            }
            order[column[v]].push(v);
            stack.extend(outs[v].iter().rev().copied());
        }
    }

    // Fewer crossings: sort each column by the mean place of its neighbours, back and forth,
    // keeping the best order found.
    let mut best = order.clone();
    let mut best_crossings = crossings(&order, &outs);
    for sweep in 0..SWEEPS {
        let down = sweep % 2 == 0;
        let columns: Vec<usize> = if down {
            (1..width).collect()
        } else {
            (0..width.saturating_sub(1)).rev().collect()
        };
        for c in columns {
            let neighbours = if down { &ins } else { &outs };
            let index = place_in_columns(&order, total);
            let mut keyed: Vec<(f32, usize)> = order[c]
                .iter()
                .enumerate()
                .map(|(i, &v)| {
                    let near = &neighbours[v];
                    #[allow(clippy::cast_precision_loss)]
                    let key = if near.is_empty() {
                        i as f32
                    } else {
                        near.iter().map(|&u| index[u] as f32).sum::<f32>() / near.len() as f32
                    };
                    (key, v)
                })
                .collect();
            keyed.sort_by(|a, b| a.0.total_cmp(&b.0));
            order[c] = keyed.into_iter().map(|(_, v)| v).collect();
        }
        let now = crossings(&order, &outs);
        if now < best_crossings {
            best_crossings = now;
            best.clone_from(&order);
        }
    }
    let order = best;

    // Rows: each node level with its neighbours, as far as the ones above it in the column
    // allow, then the column moved as a whole to suit them best.
    let mut row = vec![0.0_f32; total];
    for nodes in &order {
        for (i, &v) in nodes.iter().enumerate() {
            #[allow(clippy::cast_precision_loss)]
            let i = i as f32;
            row[v] = i;
        }
    }
    for sweep in 0..SWEEPS {
        let columns: Vec<usize> = if sweep % 2 == 0 {
            (0..width).collect()
        } else {
            (0..width).rev().collect()
        };
        for c in columns {
            let wanted: Vec<f32> = order[c]
                .iter()
                .map(|&v| {
                    let near: Vec<f32> = ins[v].iter().chain(&outs[v]).map(|&u| row[u]).collect();
                    if near.is_empty() {
                        row[v]
                    } else {
                        #[allow(clippy::cast_precision_loss)]
                        let mean = near.iter().sum::<f32>() / near.len() as f32;
                        mean
                    }
                })
                .collect();
            let mut placed = Vec::with_capacity(wanted.len());
            let mut free = f32::NEG_INFINITY;
            for (&w, v) in wanted.iter().zip(&order[c]) {
                let y = f32::max(w, free);
                free = y + 1.0 + room.get(*v).copied().unwrap_or(0.0);
                placed.push(y);
            }
            // Pushed down by those above, the column comes back up by the mean push.
            #[allow(clippy::cast_precision_loss)]
            let shift = placed.iter().zip(&wanted).map(|(p, w)| p - w).sum::<f32>()
                / placed.len().max(1) as f32;
            for (&v, y) in order[c].iter().zip(placed) {
                row[v] = y - shift;
            }
        }
    }
    (0..n).map(|v| (columns[v], row[v])).collect()
}

/// Edges with those closing cycles turned back. In a cycle through a root (a place with tokens),
/// the arcs into the root are turned back, so the flow starts there; other cycles are cut by a
/// depth-first walk from the roots, then from nodes nothing leads to, then the rest.
fn acyclic(n: usize, edges: &[(usize, usize)], roots: &[usize]) -> Vec<(usize, usize)> {
    let part = strong_parts(n, edges);
    let edges: Vec<(usize, usize)> = edges
        .iter()
        .filter(|(u, v)| u != v)
        .map(|&(u, v)| {
            if roots.contains(&v) && part[u] == part[v] {
                (v, u)
            } else {
                (u, v)
            }
        })
        .collect();
    let mut outs: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut fed = vec![false; n];
    for &(u, v) in &edges {
        outs[u].push(v);
        fed[v] = true;
    }
    // 0: not reached, 1: on the walk, 2: done.
    let mut state = vec![0_u8; n];
    let mut back: HashSet<(usize, usize)> = HashSet::new();
    let starts = roots
        .iter()
        .copied()
        .chain((0..n).filter(|&v| !fed[v]))
        .chain(0..n);
    for start in starts {
        if state[start] != 0 {
            continue;
        }
        // An explicit stack of (node, next successor to look at).
        let mut stack = vec![(start, 0)];
        state[start] = 1;
        while let Some(&(v, next)) = stack.last() {
            if let Some(&w) = outs[v].get(next) {
                if let Some(top) = stack.last_mut() {
                    top.1 += 1;
                }
                match state[w] {
                    0 => {
                        state[w] = 1;
                        stack.push((w, 0));
                    }
                    1 => {
                        back.insert((v, w));
                    }
                    _ => {}
                }
            } else {
                state[v] = 2;
                stack.pop();
            }
        }
    }
    let mut dag: Vec<(usize, usize)> = edges
        .iter()
        .filter(|(u, v)| u != v)
        .map(|&(u, v)| {
            if back.contains(&(u, v)) {
                (v, u)
            } else {
                (u, v)
            }
        })
        .collect();
    dag.sort_unstable();
    dag.dedup();
    dag
}

/// The strongly connected part of every node (nodes on a cycle together share one), by
/// Kosaraju's two walks.
fn strong_parts(n: usize, edges: &[(usize, usize)]) -> Vec<usize> {
    let mut outs: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut ins: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(u, v) in edges {
        outs[u].push(v);
        ins[v].push(u);
    }
    // Nodes in the order their walk finishes.
    let mut finished = Vec::with_capacity(n);
    let mut seen = vec![false; n];
    for start in 0..n {
        if seen[start] {
            continue;
        }
        seen[start] = true;
        let mut stack = vec![(start, 0)];
        while let Some(&(v, next)) = stack.last() {
            if let Some(&w) = outs[v].get(next) {
                if let Some(top) = stack.last_mut() {
                    top.1 += 1;
                }
                if !seen[w] {
                    seen[w] = true;
                    stack.push((w, 0));
                }
            } else {
                finished.push(v);
                stack.pop();
            }
        }
    }
    let mut part = vec![usize::MAX; n];
    let mut k = 0;
    for &start in finished.iter().rev() {
        if part[start] != usize::MAX {
            continue;
        }
        let mut stack = vec![start];
        part[start] = k;
        while let Some(v) = stack.pop() {
            for &w in &ins[v] {
                if part[w] == usize::MAX {
                    part[w] = k;
                    stack.push(w);
                }
            }
        }
        k += 1;
    }
    part
}

/// The column of each node: one after the furthest node feeding it; a node fed by nothing goes
/// just before the first node it feeds, rather than to the far left.
fn columns(n: usize, dag: &[(usize, usize)]) -> Vec<usize> {
    let mut ins: Vec<Vec<usize>> = vec![Vec::new(); n];
    let mut outs: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(u, v) in dag {
        outs[u].push(v);
        ins[v].push(u);
    }
    // Kahn's order.
    let mut waiting: Vec<usize> = ins.iter().map(Vec::len).collect();
    let mut ready: Vec<usize> = (0..n).filter(|&v| waiting[v] == 0).collect();
    let mut topo = Vec::with_capacity(n);
    while let Some(v) = ready.pop() {
        topo.push(v);
        for &w in &outs[v] {
            waiting[w] -= 1;
            if waiting[w] == 0 {
                ready.push(w);
            }
        }
    }
    let mut column = vec![0_usize; n];
    for &v in &topo {
        for &w in &outs[v] {
            column[w] = column[w].max(column[v] + 1);
        }
    }
    for &v in topo.iter().rev() {
        if ins[v].is_empty()
            && let Some(first) = outs[v].iter().map(|&w| column[w]).min()
        {
            column[v] = first.saturating_sub(1).max(column[v]);
        }
    }
    column
}

/// The place of every node within its column.
fn place_in_columns(order: &[Vec<usize>], total: usize) -> Vec<usize> {
    let mut index = vec![0; total];
    for nodes in order {
        for (i, &v) in nodes.iter().enumerate() {
            index[v] = i;
        }
    }
    index
}

/// How many pairs of arcs between neighbouring columns cross.
fn crossings(order: &[Vec<usize>], outs: &[Vec<usize>]) -> usize {
    let index = place_in_columns(order, outs.len());
    let index = &index;
    let mut count = 0;
    for nodes in order {
        let arcs: Vec<(usize, usize)> = nodes
            .iter()
            .flat_map(|&v| outs[v].iter().map(move |&w| (index[v], index[w])))
            .collect();
        for (i, a) in arcs.iter().enumerate() {
            for b in &arcs[i + 1..] {
                if (a.0 < b.0 && a.1 > b.1) || (a.0 > b.0 && a.1 < b.1) {
                    count += 1;
                }
            }
        }
    }
    count
}

/// Connected parts of a graph, each a list of its nodes in order.
fn components(n: usize, edges: &[(usize, usize)]) -> Vec<Vec<usize>> {
    let mut near: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(u, v) in edges {
        near[u].push(v);
        near[v].push(u);
    }
    let mut part = vec![usize::MAX; n];
    let mut parts: Vec<Vec<usize>> = Vec::new();
    for start in 0..n {
        if part[start] != usize::MAX {
            continue;
        }
        let k = parts.len();
        let mut nodes = Vec::new();
        let mut stack = vec![start];
        part[start] = k;
        while let Some(v) = stack.pop() {
            nodes.push(v);
            for &w in &near[v] {
                if part[w] == usize::MAX {
                    part[w] = k;
                    stack.push(w);
                }
            }
        }
        nodes.sort_unstable();
        parts.push(nodes);
    }
    parts
}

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

/// Arranges the boxes of the folded view, and the nodes in no object, along the flow: in columns,
/// boxes side by side in line. What is inside the objects stays as it is.
fn arrange_folded(net: &mut Net, nodes: &[Node]) -> bool {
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
            net.arcs[i].bends.objects.clear();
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
fn arrange_blocks(net: &Net, blocks: &[Block]) -> Vec<Vec2> {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{add_place, add_transition, connect, make_object};

    fn at(net: &Net, n: Node) -> Pos2 {
        n.position(net)
    }

    /// A line P0 → T0 → P1 → T1 → P2, drawn in a heap.
    fn chain() -> (Net, Vec<Node>) {
        let mut net = Net::new("n");
        let p0 = add_place(&mut net, Pos2::new(37.0, 11.0));
        let t0 = add_transition(&mut net, Pos2::new(-200.0, 300.0));
        let p1 = add_place(&mut net, Pos2::new(5.0, -50.0));
        let t1 = add_transition(&mut net, Pos2::new(400.0, 4.0));
        let p2 = add_place(&mut net, Pos2::new(-90.0, 90.0));
        for (a, b) in [(p0, t0), (t0, p1), (p1, t1), (t1, p2)] {
            connect(&mut net, a, b, "standard");
        }
        (net, vec![p0, t0, p1, t1, p2])
    }

    /// P1 ⇄ T1 → P2, and P2 → T2, T3, T4, each looping with a place of its own (P3, P4, P5),
    /// drawn roughly. Places with tokens: P1, P3, P4, P5.
    fn fork() -> (Net, [Node; 9]) {
        let mut net = Net::new("n");
        let place = |net: &mut Net, x: f32, y: f32, tokens: u64| {
            let p = add_place(net, Pos2::new(x, y));
            if let Node::Place(id) = p {
                net.places[id.0 as usize].initial_tokens = tokens;
            }
            p
        };
        let p1 = place(&mut net, 0.0, 0.0, 1);
        let t1 = add_transition(&mut net, Pos2::new(120.0, 0.0));
        let p2 = place(&mut net, 240.0, 0.0, 0);
        let p3 = place(&mut net, 400.0, -100.0, 1);
        let p4 = place(&mut net, 400.0, 0.0, 1);
        let p5 = place(&mut net, 400.0, 100.0, 1);
        let t2 = add_transition(&mut net, Pos2::new(520.0, -100.0));
        let t3 = add_transition(&mut net, Pos2::new(520.0, 0.0));
        let t4 = add_transition(&mut net, Pos2::new(520.0, 100.0));
        for (a, b) in [(p1, t1), (t1, p1), (t1, p2)] {
            connect(&mut net, a, b, "standard");
        }
        for (t, p) in [(t2, p3), (t3, p4), (t4, p5)] {
            for (a, b) in [(p2, t), (p, t), (t, p)] {
                connect(&mut net, a, b, "standard");
            }
        }
        (net, [p1, t1, p2, t2, t3, t4, p3, p4, p5])
    }

    #[test]
    fn a_fork_is_symmetric_and_side_places_sit_beyond_their_transition() {
        let (mut net, [p1, t1, p2, t2, t3, t4, p3, p4, p5]) = fork();
        arrange(&mut net, &[]);
        let at = |n| at(&net, n);
        // The start: P1 left of T1, on one row with P2.
        assert!(at(p1).x < at(t1).x && at(t1).x < at(p2).x);
        assert_eq!(at(p1).y, at(t1).y);
        assert_eq!(at(t1).y, at(p2).y);
        // The branches: one column, evenly spaced, centred on P2.
        let (a, b, c) = (at(t2), at(t3), at(t4));
        assert!(
            a.x == b.x && b.x == c.x && b.x > at(p2).x,
            "{a:?} {b:?} {c:?}"
        );
        assert!(a.y < b.y && b.y < c.y);
        assert_eq!(b.y - a.y, c.y - b.y, "{a:?} {b:?} {c:?}");
        assert_eq!(b.y, at(p2).y, "P2 {:?} T3 {b:?}", at(p2));
        // Each side place right of its transition, on its row.
        for (t, p) in [(t2, p3), (t3, p4), (t4, p5)] {
            assert!(at(p).x > at(t).x, "{:?} {:?}", at(t), at(p));
            assert_eq!(at(p).y, at(t).y);
        }
    }

    #[test]
    fn two_branches_lie_evenly_above_and_below_the_fork() {
        let mut net = Net::new("n");
        let p = add_place(&mut net, Pos2::new(0.0, 0.0));
        let a = add_transition(&mut net, Pos2::new(300.0, 290.0));
        let b = add_transition(&mut net, Pos2::new(110.0, -70.0));
        let (qa, qb) = (
            add_place(&mut net, Pos2::new(-50.0, 20.0)),
            add_place(&mut net, Pos2::new(600.0, 600.0)),
        );
        for (x, y) in [(p, a), (p, b), (a, qa), (b, qb)] {
            connect(&mut net, x, y, "standard");
        }
        arrange(&mut net, &[]);
        let (y, ya, yb) = (at(&net, p).y, at(&net, a).y, at(&net, b).y);
        assert_eq!(ya + yb, 2.0 * y, "{y} {ya} {yb}");
        assert_eq!((ya - yb).abs(), ROW, "{ya} {yb}");
        assert_eq!(at(&net, qa).y, ya);
        assert_eq!(at(&net, qb).y, yb);
    }

    #[test]
    fn a_middle_place_looping_with_its_transition_goes_under_it() {
        // P0 → T → P1, and R ⇄ T: T takes and gives other places, so R is not set aside.
        let (mut net, nodes) = chain();
        let r = add_place(&mut net, Pos2::new(900.0, 900.0));
        connect(&mut net, r, nodes[1], "standard");
        connect(&mut net, nodes[1], r, "standard");
        let index: HashMap<Node, usize> = nodes
            .iter()
            .chain([&r])
            .enumerate()
            .map(|(i, &n)| (n, i))
            .collect();
        let sides = side_places(&net, &index);
        assert_eq!(sides.values().map(|s| s.dx).collect::<Vec<_>>(), [0]);
        assert!(arrange(&mut net, &[]));
    }

    #[test]
    fn a_chain_goes_left_to_right_in_one_row_on_the_grid() {
        let (mut net, nodes) = chain();
        assert!(arrange(&mut net, &[]));
        let xs: Vec<f32> = nodes.iter().map(|&n| at(&net, n).x).collect();
        assert!(xs.windows(2).all(|w| w[1] > w[0]), "{xs:?}");
        let y = at(&net, nodes[0]).y;
        assert!(nodes.iter().all(|&n| at(&net, n).y == y));
        for &n in &nodes {
            let p = at(&net, n);
            assert_eq!((p.x % GRID, p.y % GRID), (0.0, 0.0), "{p:?}");
        }
        // The top-left corner stays where it was, on the grid.
        assert_eq!(xs[0], snap(-200.0));
        // Arranging again moves nothing.
        assert!(!arrange(&mut net, &[]));
    }

    #[test]
    fn a_cycle_is_cut_where_the_tokens_are() {
        // Free → Seize → Busy → Release → Free: the flow starts at Free, which has the token.
        let mut net = Net::new("n");
        let busy = add_place(&mut net, Pos2::ZERO);
        let release = add_transition(&mut net, Pos2::ZERO);
        let free = add_place(&mut net, Pos2::ZERO);
        let seize = add_transition(&mut net, Pos2::ZERO);
        net.places[1].initial_tokens = 1;
        for (a, b) in [
            (free, seize),
            (seize, busy),
            (busy, release),
            (release, free),
        ] {
            connect(&mut net, a, b, "standard");
        }
        arrange(&mut net, &[]);
        let x = |n| at(&net, n).x;
        assert!(x(free) < x(seize) && x(seize) < x(busy) && x(busy) < x(release));
    }

    #[test]
    fn branches_share_a_column_without_overlapping() {
        // P → T1, T2 → Q1, Q2: the two branches side by side in their columns.
        let mut net = Net::new("n");
        let p = add_place(&mut net, Pos2::ZERO);
        let mut ends = Vec::new();
        for _ in 0..2 {
            let t = add_transition(&mut net, Pos2::ZERO);
            let q = add_place(&mut net, Pos2::ZERO);
            connect(&mut net, p, t, "standard");
            connect(&mut net, t, q, "standard");
            ends.push((t, q));
        }
        arrange(&mut net, &[]);
        let (t1, t2) = (at(&net, ends[0].0), at(&net, ends[1].0));
        assert_eq!(t1.x, t2.x);
        assert!((t1.y - t2.y).abs() >= ROW - GRID);
        // P sits level between them.
        let py = at(&net, p).y;
        assert!(py > t1.y.min(t2.y) && py < t1.y.max(t2.y));
    }

    #[test]
    fn crossings_are_undone() {
        // Two parallel lines A0→A1→A2 and B0→B1→B2 whose middle nodes start swapped.
        let edges = [(0, 1), (1, 2), (3, 4), (4, 5)];
        let placed = layered(6, &edges, &[], &[], &[]);
        let row = |v: usize| placed[v].1;
        assert_eq!(row(0) < row(3), row(1) < row(4));
        assert_eq!(row(1) < row(4), row(2) < row(5));
        // An arc over two columns keeps nodes out of its way.
        let placed = layered(4, &[(0, 1), (1, 2), (0, 2), (3, 1)], &[], &[], &[]);
        assert!(placed.iter().all(|p| p.1.is_finite()));
    }

    #[test]
    fn objects_are_laid_out_as_blocks_along_the_flow() {
        // Generator → (shared queue) → Server, drawn the wrong way round.
        let mut net = Net::new("n");
        let queue = add_place(&mut net, Pos2::new(0.0, 0.0));
        let serve = add_transition(&mut net, Pos2::new(60.0, 0.0));
        let done = add_place(&mut net, Pos2::new(120.0, 0.0));
        connect(&mut net, queue, serve, "standard");
        connect(&mut net, serve, done, "standard");
        let server = make_object(&mut net, &[queue, serve, done]);
        let ready = add_place(&mut net, Pos2::new(500.0, 0.0));
        let emit = add_transition(&mut net, Pos2::new(560.0, 0.0));
        let Node::Place(r) = ready else {
            unreachable!()
        };
        net.places[r.0 as usize].initial_tokens = 1;
        connect(&mut net, ready, emit, "standard");
        connect(&mut net, emit, ready, "standard");
        let generator = make_object(&mut net, &[ready, emit]);
        let Node::Place(q) = queue else {
            unreachable!()
        };
        let out = diagram::add_reference(&mut net, q, Some(generator));
        connect(&mut net, emit, Node::Place(out), "standard");

        arrange(&mut net, &[]);
        let frames = diagram::frames(&net);
        let rect = |o| frames.iter().find(|f| f.object == o).unwrap().rect;
        // The generator comes first, and the frames do not overlap.
        assert!(rect(generator).max.x < rect(server).min.x);
        assert!(!rect(generator).intersects(rect(server)));
    }

    #[test]
    fn nested_objects_are_laid_out_inside_their_frames() {
        // A source outside; a bank with a queue and two cashiers taking from it.
        let mut net = Net::new("bank");
        let bank = net.add_object("Bank", 0);
        let arrive = net.add_transition("Arrive", 0);
        let queue = net.add_place("Queue", 0);
        net.places[queue.0 as usize].object = Some(bank);
        let ready = net.add_place("Ready", 1);
        net.add_input(ready, arrive, 1, "standard");
        net.add_output(arrive, ready, 1);
        let entry = net.add_place("Queue", 0);
        net.places[entry.0 as usize].reference = Some(queue);
        net.add_output(arrive, entry, 1);
        for k in 1..=2 {
            let cashier = net.add_object(format!("Cashier {k}"), 0);
            net.objects[cashier.0 as usize].parent = Some(bank);
            let take = net.add_place("Queue", 0);
            net.places[take.0 as usize].reference = Some(queue);
            net.places[take.0 as usize].object = Some(cashier);
            let serve = net.add_transition("Serve", 0);
            net.transitions[serve.0 as usize].object = Some(cashier);
            let done = net.add_place("Done", 0);
            net.places[done.0 as usize].object = Some(cashier);
            net.add_input(take, serve, 1, "standard");
            net.add_output(serve, done, 1);
        }
        // All on one point.
        for p in &mut net.places {
            p.position = [100.0, 100.0];
        }
        for t in &mut net.transitions {
            t.position = [100.0, 100.0];
        }
        assert!(arrange(&mut net, &[]));

        let frames = diagram::frames(&net);
        let space = |o: u32| {
            let f = frames.iter().find(|f| f.object.0 == o).unwrap();
            f.rect.union(f.title)
        };
        let (bank_frame, one, two) = (space(0), space(1), space(2));
        assert!(bank_frame.contains_rect(one) && bank_frame.contains_rect(two));
        assert!(!one.intersects(two), "{one:?} {two:?}");
        // The source is outside the bank, before it along the flow.
        let source = Node::Transition(arrive).position(&net);
        assert!(!bank_frame.contains(source));
        assert!(source.x < bank_frame.min.x);
        // The bank's own queue is not inside either cashier.
        let q = Node::Place(queue).position(&net);
        assert!(bank_frame.contains(q) && !one.contains(q) && !two.contains(q));
    }

    #[test]
    fn only_the_chosen_nodes_move() {
        let (mut net, nodes) = chain();
        let other = add_place(&mut net, Pos2::new(999.0, 999.0));
        arrange(&mut net, &nodes[..3]);
        assert_eq!(at(&net, other), Pos2::new(999.0, 999.0));
        assert_eq!(at(&net, nodes[3]), Pos2::new(400.0, 4.0));
    }

    #[test]
    fn folded_boxes_go_along_the_flow_in_line_and_keep_what_is_inside() {
        use crate::diagram::add_reference;
        let mut net = Net::new("boxes");
        // A source, three servers fed by it, and a sink they feed: drawn in a heap.
        let node = |net: &mut Net, k: u8| {
            let at = Pos2::new(37.0 * f32::from(k), 23.0 * f32::from(k));
            (
                add_transition(net, at),
                add_place(net, at + Vec2::new(0.0, 100.0)),
            )
        };
        let mut parts = Vec::new();
        for k in 0..5 {
            let (t, p) = node(&mut net, k);
            let o = make_object(&mut net, &[t, p]);
            connect(&mut net, t, p, "standard");
            parts.push((o, t, p));
        }
        let link = |net: &mut Net, from: usize, to: usize| {
            let (Node::Place(p), (o, t, _)) = (parts[from].2, parts[to]) else {
                unreachable!()
            };
            let r = add_reference(net, p, Some(o));
            connect(net, Node::Place(r), t, "standard");
            r
        };
        for k in 1..4 {
            link(&mut net, 0, k);
            link(&mut net, k, 4);
        }
        crate::views::show(&mut net, View::Objects);
        let open: Vec<Pos2> = diagram::nodes(&net).map(|n| at(&net, n)).collect();
        crate::views::show(&mut net, View::Folded);
        assert!(arrange(&mut net, &[]));
        let boxes: Vec<Rect> = diagram::frames(&net).iter().map(|f| f.rect).collect();
        assert!(boxes[0].max.x < boxes[1].min.x && boxes[1].max.x < boxes[4].min.x);
        for k in [1, 3] {
            assert_eq!(boxes[k].center().x, boxes[2].center().x);
            assert!(!boxes[k].expand(20.0).intersects(boxes[2]));
        }
        let middle = |r: Rect| r.center().y;
        assert!((middle(boxes[0]) - middle(boxes[4])).abs() <= 10.0);
        let mut rows = [middle(boxes[1]), middle(boxes[2]), middle(boxes[3])];
        rows.sort_by(f32::total_cmp);
        // A box an odd number of grid squares high is half a square off one of an even number.
        assert!((rows[1] - middle(boxes[0])).abs() <= 10.0);
        assert_eq!(rows[2] - rows[1], rows[1] - rows[0]);
        assert!(!arrange(&mut net, &[]), "once more changes nothing");
        crate::views::show(&mut net, View::Objects);
        let back: Vec<Pos2> = diagram::nodes(&net).map(|n| at(&net, n)).collect();
        assert_eq!(back, open);
    }

    /// P1 ⇄ T1 → P4 → T3 → P7 → T4 → P9, T3 and T4 each with a resource, in three objects.
    #[test]
    fn a_net_is_laid_out_as_if_it_had_no_objects_and_resources_go_under() {
        use crate::diagram::add_reference;
        let mut net = Net::new("line");
        let p = |net: &mut Net| add_place(net, Pos2::ZERO);
        let [p1, p4, p6, p7, p8, p9] = [0; 6].map(|_| p(&mut net));
        let [t1, t3, t4] = [0; 3].map(|_| add_transition(&mut net, Pos2::ZERO));
        make_object(&mut net, &[p1, t1, p4]);
        let two = make_object(&mut net, &[t3, p6, p7]);
        let three = make_object(&mut net, &[t4, p8, p9]);
        let reference = |net: &mut Net, p: Node, o| {
            let Node::Place(p) = p else { unreachable!() };
            Node::Place(add_reference(net, p, Some(o)))
        };
        let r4 = reference(&mut net, p4, two);
        let r7 = reference(&mut net, p7, three);
        for (a, b) in [
            (p1, t1),
            (t1, p1),
            (t1, p4),
            (r4, t3),
            (p6, t3),
            (t3, p6),
            (t3, p7),
            (r7, t4),
            (p8, t4),
            (t4, p8),
            (t4, p9),
        ] {
            connect(&mut net, a, b, "standard");
        }
        net.places[0].initial_tokens = 1;
        net.views = View::ALL.to_vec();
        crate::views::show(&mut net, View::Net);
        assert!(arrange(&mut net, &[]));
        let start = at(&net, p1);
        for (k, n) in (0_u8..).zip([p1, t1, p4, t3, p7, t4, p9]) {
            assert_eq!(at(&net, n), start + Vec2::new(COLUMN * f32::from(k), 0.0));
        }
        assert_eq!(at(&net, p6), at(&net, t3) + Vec2::new(0.0, ROW));
        assert_eq!(at(&net, p8), at(&net, t4) + Vec2::new(0.0, ROW));
        assert_eq!(at(&net, r4), at(&net, p4));
        assert!(!arrange(&mut net, &[]), "once more changes nothing");
    }

    #[test]
    fn parallel_transitions_get_room_for_their_resources() {
        let mut net = Net::new("servers");
        let queue = add_place(&mut net, Pos2::ZERO);
        let done = add_place(&mut net, Pos2::ZERO);
        let mut servers = Vec::new();
        for _ in 0..3 {
            let t = add_transition(&mut net, Pos2::ZERO);
            let free = add_place(&mut net, Pos2::ZERO);
            for (a, b) in [(queue, t), (t, done), (free, t), (t, free)] {
                connect(&mut net, a, b, "standard");
            }
            servers.push((t, free));
        }
        net.places[0].initial_tokens = 1;
        arrange(&mut net, &[]);
        let all: Vec<Pos2> = diagram::nodes(&net).map(|n| at(&net, n)).collect();
        for (i, a) in all.iter().enumerate() {
            assert!(all[i + 1..].iter().all(|b| (*a - *b).length() >= 60.0));
        }
        for (t, free) in servers {
            assert_eq!(at(&net, free), at(&net, t) + Vec2::new(0.0, ROW));
        }
    }
}
