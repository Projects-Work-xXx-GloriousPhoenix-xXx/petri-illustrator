//! Tests of [`super`].

mod objects;

use super::arcs::{
    Connect, PARALLEL_SPACING, arc_at, arc_paths, connect, drawing_order, put_over, reverse,
};
use super::editing::{add_place, add_transition, delete_all, extract, merge, select_in_rect};
use super::{Node, Selection, node_at, place_id, transition_id};
use crate::geometry::TRANSITION_SIZE;
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Direction, Net};

fn two_nodes() -> (Net, Node, Node) {
    let mut net = Net::new("n");
    let p = add_place(&mut net, Pos2::new(0.0, 0.0));
    let t = add_transition(&mut net, Pos2::new(100.0, 0.0));
    (net, p, t)
}

#[test]
fn an_arc_put_over_the_others_is_drawn_last_and_clicked_first() {
    let mut net = Net::new("order");
    for (y, z) in [(0.0, 100.0), (100.0, 0.0), (300.0, 300.0)] {
        let p = add_place(&mut net, Pos2::new(0.0, y));
        let t = add_transition(&mut net, Pos2::new(200.0, z));
        connect(&mut net, p, t, "standard");
    }
    let paths = arc_paths(&net);
    let middle = Pos2::new((paths[0].points[0].x + paths[0].points[1].x) / 2.0, 50.0);
    assert_eq!(drawing_order(&net.arcs), [0, 1, 2]);
    assert!(put_over(&mut net.arcs, &[0], true));
    assert_eq!(drawing_order(&net.arcs), [1, 2, 0]);
    assert_eq!(arc_at(&net.arcs, &paths, middle, 6.0), Some(0));
    // It is there already.
    assert!(!put_over(&mut net.arcs, &[0], true));
    assert!(put_over(&mut net.arcs, &[0], false));
    assert_eq!(drawing_order(&net.arcs), [0, 1, 2]);
    assert_eq!(arc_at(&net.arcs, &paths, middle, 6.0), Some(1));
    assert!(!put_over(&mut net.arcs, &[0, 1, 2], true));
}

#[test]
fn new_nodes_get_free_names() {
    let (mut net, p, _) = two_nodes();
    add_place(&mut net, Pos2::ZERO);
    delete_all(&mut net, &[Selection::Node(p)]);
    let third = add_place(&mut net, Pos2::ZERO);
    // P1 was deleted, P2 still exists, so the new place takes P1 again.
    assert_eq!(third.name(&net), "P1");
}

#[test]
fn connecting_decides_direction_and_refuses_bad_arcs() {
    let (mut net, p, t) = two_nodes();
    assert_eq!(connect(&mut net, p, t, "inhibitor"), Connect::Added(0));
    assert_eq!(net.arcs[0].direction, Direction::Input);
    assert_eq!(net.arcs[0].kind, "inhibitor");

    assert_eq!(
        connect(&mut net, t, p, "inhibitor"),
        Connect::AddedStandardOutput(1)
    );
    assert_eq!(net.arcs[1].direction, Direction::Output);
    assert_eq!(net.arcs[1].kind, "standard");

    assert_eq!(
        connect(&mut net, p, t, "inhibitor"),
        Connect::WeightAdded(0)
    );
    assert_eq!(
        connect(&mut net, p, t, "inhibitor"),
        Connect::WeightAdded(0)
    );
    assert_eq!(net.arcs[0].weight, 3);
    assert_eq!(connect(&mut net, t, p, "standard"), Connect::WeightAdded(1));
    assert_eq!(net.arcs[1].weight, 2);
    // Another kind between the same nodes is a separate arc.
    assert_eq!(connect(&mut net, p, t, "standard"), Connect::Added(2));
    net.arcs[2].kind = "dynamic-priority".to_owned();
    net.arcs[2].weight = -1;
    assert_eq!(
        connect(&mut net, p, t, "dynamic-priority"),
        Connect::WeightAdded(2)
    );
    assert_eq!(net.arcs[2].weight, -2);
    assert_eq!(connect(&mut net, p, p, "standard"), Connect::SameKindOfNode);
}

#[test]
fn hit_testing_nodes_and_arcs() {
    let (mut net, p, t) = two_nodes();
    connect(&mut net, p, t, "standard");
    assert_eq!(node_at(&net, Pos2::new(3.0, 3.0), 0.0), Some(p));
    assert_eq!(node_at(&net, Pos2::new(100.0, 15.0), 0.0), Some(t));
    assert_eq!(node_at(&net, Pos2::new(50.0, 0.0), 0.0), None);

    let paths = arc_paths(&net);
    assert_eq!(
        arc_at(&net.arcs, &paths, Pos2::new(50.0, 2.0), 4.0),
        Some(0)
    );
    assert_eq!(arc_at(&net.arcs, &paths, Pos2::new(50.0, 30.0), 4.0), None);
}

#[test]
fn opposite_arcs_are_parallel_lines() {
    let (mut net, p, t) = two_nodes();
    connect(&mut net, p, t, "standard");
    connect(&mut net, t, p, "standard");
    let paths = arc_paths(&net);
    let mid = |i: usize| paths[i].label;
    assert!(mid(0).distance(mid(1)) > PARALLEL_SPACING * 0.9);
    // Their labels are on the outer sides, not between them.
    let outer = |i: usize, j: usize| (mid(i) - mid(j)).dot(paths[i].label_side) > 0.0;
    assert!(outer(0, 1) && outer(1, 0));
    // Each arc still ends at its target's edge.
    let end_of_input = *paths[0].points.last().unwrap();
    assert!(t.shape(&net).contains(end_of_input, 0.5));
}

#[test]
fn an_arc_bent_leaves_the_one_beside_it() {
    let (mut net, p, t) = two_nodes();
    connect(&mut net, p, t, "standard");
    let alone = arc_paths(&net)[0].points.clone();
    connect(&mut net, t, p, "standard");
    let beside = arc_paths(&net)[0].points.clone();
    assert_ne!(beside, alone);
    super::set_bends(
        &mut net,
        1,
        &[Pos2::new(100.0, -80.0), Pos2::new(0.0, -80.0)],
    );
    assert_eq!(arc_paths(&net)[0].points, beside);
    // Drawn by an older version, the straight one went to the middle: so it stays there.
    net.arcs[1].bends.ends_mut(net.view).beside = false;
    assert_eq!(arc_paths(&net)[0].points, alone);
}

#[test]
fn parallel_arcs_reaching_a_transition_end_on_still_hit_it() {
    let mut net = Net::new("n");
    let p = add_place(&mut net, Pos2::new(0.0, 200.0));
    let t = add_transition(&mut net, Pos2::new(0.0, 0.0));
    connect(&mut net, p, t, "standard");
    connect(&mut net, t, p, "standard");
    let paths = arc_paths(&net);
    for path in &paths {
        let (first, last) = (path.points[0], *path.points.last().unwrap());
        for end in [first, last] {
            let on_place = p.shape(&net).contains(end, 0.5);
            let on_transition = t.shape(&net).contains(end, 0.5);
            assert!(
                on_place || on_transition,
                "arc end {end:?} is on neither node"
            );
        }
        // The end at the transition is on its bottom edge, not inside the bar.
        let at_transition = if t.shape(&net).contains(first, 0.5) {
            first
        } else {
            last
        };
        assert!((at_transition.y - TRANSITION_SIZE.y / 2.0).abs() < 1e-3);
    }
    assert!(paths[0].label.distance(paths[1].label) > 4.0);
}

#[test]
fn reversing_an_arc() {
    let (mut net, p, t) = two_nodes();
    connect(&mut net, p, t, "inhibitor");
    assert!(reverse(&mut net, 0));
    assert_eq!(net.arcs[0].direction, Direction::Output);
    assert_eq!(net.arcs[0].kind, "standard");
    assert!(reverse(&mut net, 0));
    assert_eq!(net.arcs[0].direction, Direction::Input);

    // Refuses to create a duplicate of an existing arc.
    connect(&mut net, t, p, "standard");
    assert!(!reverse(&mut net, 0));
    assert_eq!(net.arcs[0].direction, Direction::Input);
}

#[test]
fn deleting_several_items_at_once() {
    let mut net = Net::new("n");
    let p1 = add_place(&mut net, Pos2::ZERO);
    let p2 = add_place(&mut net, Pos2::new(0.0, 100.0));
    let p3 = add_place(&mut net, Pos2::new(0.0, 200.0));
    let t = add_transition(&mut net, Pos2::new(100.0, 0.0));
    connect(&mut net, p1, t, "standard");
    connect(&mut net, t, p3, "standard");
    connect(&mut net, p2, t, "inhibitor");
    // P1, P3 and the inhibitor arc: only P2 and T are left, with no arcs.
    delete_all(
        &mut net,
        &[Selection::Node(p3), Selection::Arc(2), Selection::Node(p1)],
    );
    assert_eq!(net.places.len(), 1);
    assert_eq!(net.places[0].name, "P2");
    assert!(net.arcs.is_empty());
}

#[test]
fn box_selection_takes_nodes_and_arcs_between_them() {
    let (mut net, p, t) = two_nodes();
    connect(&mut net, p, t, "standard");
    let far = add_place(&mut net, Pos2::new(500.0, 500.0));
    let items = select_in_rect(
        &net,
        Rect::from_min_max(Pos2::new(-30.0, -30.0), Pos2::new(130.0, 30.0)),
    );
    assert!(items.contains(&Selection::Node(p)));
    assert!(items.contains(&Selection::Node(t)));
    assert!(items.contains(&Selection::Arc(0)));
    assert!(!items.contains(&Selection::Node(far)));
}

#[test]
fn copy_and_paste_renames_and_keeps_arcs() {
    let (mut net, p, t) = two_nodes();
    connect(&mut net, p, t, "inhibitor");
    let fragment = extract(&net, &[Selection::Node(p), Selection::Node(t)]);
    assert_eq!(fragment.arcs.len(), 1);

    let added = merge(&mut net, &fragment, Vec2::new(0.0, 100.0));
    assert_eq!(added.len(), 3);
    assert_eq!(net.places[1].name, "P2");
    assert_eq!(net.transitions[1].name, "T2");
    assert_eq!(net.places[1].position, [0.0, 100.0]);
    let copy = &net.arcs[1];
    assert_eq!(
        (copy.place, copy.transition),
        (place_id(1), transition_id(1))
    );
    assert_eq!(copy.kind, "inhibitor");
    net.validate(&petri_core::ArcKindRegistry::with_builtins())
        .unwrap();
}

#[test]
fn pasting_brings_the_parameters_the_copy_is_bound_to() {
    let mut net = Net::new("a");
    let p = add_place(&mut net, Pos2::ZERO);
    net.symbols = vec![
        petri_core::Symbol {
            name: "N".into(),
            value: 3.0,
        },
        petri_core::Symbol {
            name: "unused".into(),
            value: 1.0,
        },
    ];
    net.places[0].tokens_symbol = Some("N".into());
    let fragment = extract(&net, &[Selection::Node(p)]);
    assert_eq!(fragment.symbols.len(), 1);

    let mut other = Net::new("b");
    merge(&mut other, &fragment, Vec2::ZERO);
    assert_eq!(other.symbol("N").map(|s| s.value), Some(3.0));
    // A parameter of the same name already there keeps its value.
    let mut third = Net::new("c");
    third.symbols.push(petri_core::Symbol {
        name: "N".into(),
        value: 9.0,
    });
    merge(&mut third, &fragment, Vec2::ZERO);
    assert_eq!(third.symbols.len(), 1);
    assert_eq!(third.symbol("N").map(|s| s.value), Some(9.0));
}

#[test]
fn copying_leaves_out_arcs_to_unselected_nodes() {
    let (mut net, p, t) = two_nodes();
    connect(&mut net, p, t, "standard");
    let fragment = extract(&net, &[Selection::Node(p)]);
    assert_eq!(fragment.places.len(), 1);
    assert!(fragment.arcs.is_empty());
}

#[test]
fn deleting_a_node_removes_its_arcs() {
    let (mut net, p, t) = two_nodes();
    connect(&mut net, p, t, "standard");
    delete_all(&mut net, &[Selection::Node(t)]);
    assert!(net.arcs.is_empty());
    assert!(!Selection::Node(t).exists(&net));
}
