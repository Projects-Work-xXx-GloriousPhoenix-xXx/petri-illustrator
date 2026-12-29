//! Tests of [`super`].

use super::checks::unfinished;
use super::{Node, all_nodes};
use petri_core::{Arc, ArcKindRegistry, Direction, Net, PlaceId, TransitionId};

fn arc(place: u32, transition: u32, direction: Direction, kind: &str) -> Arc {
    Arc {
        colours: petri_core::ArcColours::default(),
        place: PlaceId(place),
        transition: TransitionId(transition),
        direction,
        weight: 1,
        kind: kind.to_owned(),
        number: None,
        weight_symbol: None,
        bends: petri_core::ArcBends::default(),
        color: None,
        order: 0,
    }
}

/// P0 → T0 → P1, all in no object.
fn chain() -> Net {
    let mut net = Net::default();
    net.add_place("P0", 1);
    net.add_place("P1", 0);
    net.add_transition("T0", 0);
    net.arcs.push(arc(0, 0, Direction::Input, "standard"));
    net.arcs.push(arc(1, 0, Direction::Output, "standard"));
    net
}

fn all(net: &Net) -> Vec<Node> {
    all_nodes(net)
}

#[test]
fn a_chain_is_finished() {
    let net = chain();
    assert!(unfinished(&net, &ArcKindRegistry::with_builtins(), &all(&net)).is_empty());
}

#[test]
fn nothing_is_not_an_object() {
    let net = Net::default();
    assert_eq!(
        unfinished(&net, &ArcKindRegistry::with_builtins(), &[]).len(),
        1
    );
}

#[test]
fn nodes_without_arcs_are_named() {
    let mut net = Net::default();
    net.add_place("P1", 0);
    net.add_place("P2", 0);
    net.add_transition("T1", 0);
    let problems = unfinished(&net, &ArcKindRegistry::with_builtins(), &all(&net));
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems[0].starts_with("T1 takes no tokens"));
    assert!(problems[1].starts_with("T1 puts no tokens out"));
    assert!(problems[2].starts_with("P1, P2 are connected to nothing"));
}

#[test]
fn an_arc_that_takes_nothing_is_no_input() {
    let registry = ArcKindRegistry::with_builtins();
    for kind in ["information", "inhibitor", "hold", "dynamic-priority"] {
        let mut net = chain();
        net.arcs[0].kind = kind.to_owned();
        let problems = unfinished(&net, &registry, &all(&net));
        assert_eq!(problems.len(), 1, "{kind}: {problems:?}");
        assert!(problems[0].starts_with("T0 takes no tokens"), "{kind}");
    }
}

#[test]
fn a_place_used_through_a_reference_is_connected() {
    let mut net = chain();
    // P2 has no arc of its own; the reference R stands for it and has one.
    net.add_place("P2", 0);
    let r = net.add_place("R", 0);
    net.places[r.0 as usize].reference = Some(PlaceId(2));
    net.arcs.push(arc(r.0, 0, Direction::Input, "standard"));
    assert!(unfinished(&net, &ArcKindRegistry::with_builtins(), &all(&net)).is_empty());
}
