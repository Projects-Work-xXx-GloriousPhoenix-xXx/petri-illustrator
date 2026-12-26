//! Tests of [`super`].

use super::{After, OMEGA, ReachabilityTree};
use petri_core::{ArcKindRegistry, Net, ObjectId, PlaceId, TransitionId};

fn tree(net: &Net, priorities: bool, most: usize) -> ReachabilityTree {
    let registry = ArcKindRegistry::with_builtins();
    let mut tree = ReachabilityTree::new(net, &registry, priorities).unwrap();
    tree.open_levels(most, &registry).unwrap();
    tree
}

fn markings(tree: &ReachabilityTree) -> Vec<&[u64]> {
    tree.nodes.iter().map(|n| n.tokens.as_slice()).collect()
}

fn states(tree: &ReachabilityTree) -> usize {
    tree.first.len()
}

/// Adds to `net` a machine of two states, on and off, of `object`.
fn machine(net: &mut Net, object: Option<ObjectId>) {
    let (on, off) = (net.add_place("on", 1), net.add_place("off", 0));
    for (from, to) in [(on, off), (off, on)] {
        let t = net.add_transition("t", 0);
        net.add_input(from, t, 1, "standard");
        net.add_output(t, to, 1);
        net.transitions[t.0 as usize].object = object;
        net.places[from.0 as usize].object = object;
    }
}

#[test]
fn a_marking_seen_before_ends_its_branch() {
    let mut net = Net::new("n");
    machine(&mut net, None);
    let tree = tree(&net, false, 100);
    assert_eq!(markings(&tree), [[1, 0], [0, 1], [1, 0]]);
    assert_eq!(tree.nodes[2].after, After::Again(0));
    assert_eq!(tree.nodes[2].by, Some((TransitionId(1), 1)));
    assert!(tree.is_whole());
}

/// The net of the textbooks: a source of tokens, and one that needs three of them.
#[test]
fn a_place_without_bounds_gets_omega() {
    let mut net = Net::new("n");
    let p = net.add_place("p", 0);
    let done = net.add_place("done", 0);
    let source = net.add_transition("source", 0);
    let sink = net.add_transition("sink", 0);
    net.add_output(source, p, 1);
    net.add_input(p, sink, 3, "standard");
    net.add_output(sink, done, 1);
    let whole = tree(&net, false, 100);
    assert!(whole.is_whole() && whole.finds_unbounded());
    assert_eq!(whole.nodes[1].tokens, [OMEGA, 0]);
    assert_eq!(
        markings(&whole)[2..],
        [[OMEGA, 0], [OMEGA, OMEGA], [OMEGA, OMEGA], [OMEGA, OMEGA]]
    );

    // Nothing is said of a net with an inhibitor arc: its markings go on.
    net.add_input(done, source, 5, "inhibitor");
    let part = tree(&net, false, 10);
    assert!(!part.is_whole() && !part.finds_unbounded());
    assert!(part.nodes.len() <= 10);
    let level = part.nodes.last().unwrap().level;
    for node in &part.nodes {
        assert!(node.after != After::More || node.level == level);
    }
    assert!(!tree(&net, true, 10).finds_unbounded());
}

#[test]
fn with_priorities_the_preferred_ones_take_first() {
    let mut net = Net::new("n");
    let p = net.add_place("p", 3);
    let out = net.add_place("out", 0);
    let first = net.add_transition("first", 1);
    let second = net.add_transition("second", 0);
    for t in [first, second] {
        net.add_input(p, t, 1, "standard");
        net.add_output(t, out, 1);
    }
    let firing = |net: &Net, priorities| -> Vec<u32> {
        let tree = tree(net, priorities, 1);
        let by = |&c: &usize| tree.nodes[c].by.unwrap().0.0;
        tree.nodes[0].children.iter().map(by).collect()
    };
    assert_eq!(firing(&net, false), [0, 1]);
    assert_eq!(firing(&net, true), [0], "it takes all three");
    net.transitions[first.0 as usize].channels = Some(2);
    assert_eq!(firing(&net, true), [0, 1], "one is left");
    net.transitions[first.0 as usize].channels = None;
    net.arcs[0].weight = 2;
    assert_eq!(firing(&net, true), [0, 1], "one is left");
    net.add_input(p, second, 1, "dynamic-priority");
    assert_eq!(firing(&net, true), [1], "3 beats 1");
}

#[test]
fn a_dead_marking_is_told() {
    let mut net = Net::new("n");
    let p = net.add_place("p", 1);
    let t = net.add_transition("t", 0);
    net.add_input(p, t, 1, "standard");
    let tree = tree(&net, false, 100);
    assert_eq!(tree.nodes[1].after, After::Dead);
    assert!(tree.is_whole());
}

/// Of 200 machines only how many are on matters.
#[test]
fn copies_in_the_same_state_are_one_branch() {
    let mut net = Net::new("n");
    let o = net.add_object("Machine", 0);
    net.objects[0].count = 200;
    machine(&mut net, Some(o));
    let whole = tree(&net, false, 10_000);
    assert_eq!(states(&whole), 201);
    assert!(whole.is_whole());
    assert_eq!(whole.nodes[1].by, Some((TransitionId(0), 200)));
    let on = whole.tokens(1, PlaceId(0));
    assert_eq!((on.len(), on.iter().sum::<u64>()), (200, 199));
}

/// Two machines, the second with another place to go to: which one went matters.
#[test]
fn copies_that_differ_are_told_apart() {
    let mut net = Net::new("n");
    let o = net.add_object("Machine", 0);
    net.objects[0].count = 2;
    let [a, b] = ["A", "B"].map(|n| net.add_place(n, 0));
    let ready = net.add_place("ready", 1);
    let done = net.add_place("", 0);
    let t = net.add_transition("t", 0);
    for p in [ready, done] {
        net.places[p.0 as usize].object = Some(o);
    }
    net.transitions[t.0 as usize].object = Some(o);
    net.places[done.0 as usize].reference = Some(a);
    net.add_input(ready, t, 1, "standard");
    net.add_output(t, done, 1);
    assert_eq!(states(&tree(&net, false, 100)), 3);
    net.places[done.0 as usize].copy_references = vec![None, Some(b)];
    assert_eq!(states(&tree(&net, false, 100)), 4);
}

/// Two halls of two machines: a hall has 0, 1 or 2 on, and the halls are alike.
#[test]
fn copies_inside_copies_are_alike_too() {
    let mut net = Net::new("n");
    let hall = net.add_object("Hall", 0);
    let o = net.add_object("Machine", 0);
    net.objects[1].parent = Some(hall);
    net.objects[0].count = 2;
    net.objects[1].count = 2;
    machine(&mut net, Some(o));
    assert_eq!(states(&tree(&net, false, 1000)), 6);
    assert_eq!(states(&tree(&net, true, 1000)), 6);
    // Four machines each drawn are all told apart.
    let mut drawn = Net::new("n");
    for _ in 0..4 {
        machine(&mut drawn, None);
    }
    assert_eq!(states(&tree(&drawn, false, 1000)), 16);
}
