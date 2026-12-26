//! Nodes in columns along the arcs, with few crossings.

use std::collections::HashSet;

/// Rounds of the order and position heuristics.
const SWEEPS: usize = 12;

/// A layered layout of a graph of `n` nodes: for each node its column and its row (rows may be
/// fractional; neighbours in a column are at least 1 apart). `edges` set the columns; `soft`
/// ones (arcs that only read a place) do not, but keep their ends near each other. `roots`
/// start the flow: a cycle through one is cut just before it. `room`: how many rows each node
/// needs free under it (none for those past its end).
pub(super) fn layered(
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
pub(super) fn components(n: usize, edges: &[(usize, usize)]) -> Vec<Vec<usize>> {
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
