//! Tests of [`super`].

use super::layered::layered;
use super::{COLUMN, GRID, ROW, arrange, side_places, snap};
use crate::diagram;
use crate::diagram::{Node, add_place, add_transition, connect, make_object};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, View};
use std::collections::HashMap;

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
