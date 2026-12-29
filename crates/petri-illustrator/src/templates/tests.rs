//! Tests of [`super`].

mod follow;
mod nested;

use super::adopt::{adopt_arcs, adopt_moves, set_template_label, set_template_shared};
use super::derive::{derive_all, rotate};
use super::make::from_object;
use super::turn::{GRID, crossing_look};
use super::{place_instance, template_of};
use crate::diagram;
use crate::diagram::{Node, add_place, add_reference, add_transition, connect, make_object};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{ArcKindRegistry, Direction, Net, ObjectId, Orientation, PlaceId, TransitionId};

/// A dispatcher with two queues, and a cashier object serving the first one through a
/// reference place.
fn bank() -> (Net, ObjectId, PlaceId, PlaceId) {
    let mut net = Net::new("bank");
    let q1 = add_place(&mut net, Pos2::new(0.0, 0.0));
    let q2 = add_place(&mut net, Pos2::new(0.0, 100.0));
    make_object(&mut net, &[q1, q2]);
    let (Node::Place(q1), Node::Place(q2)) = (q1, q2) else {
        unreachable!()
    };
    let serve = add_transition(&mut net, Pos2::new(300.0, 0.0));
    let done = add_place(&mut net, Pos2::new(380.0, 0.0));
    let cashier = make_object(&mut net, &[serve, done]);
    let queue = add_reference(&mut net, q1, Some(cashier));
    connect(&mut net, Node::Place(queue), serve, "standard");
    connect(&mut net, serve, done, "standard");
    net.objects[cashier.0 as usize].name = "Cashier".into();
    (net, cashier, q1, q2)
}

fn serve_of(net: &Net, o: ObjectId) -> TransitionId {
    diagram::members(net, o)
        .into_iter()
        .find_map(|n| match n {
            Node::Transition(t) => Some(t),
            Node::Place(_) => None,
        })
        .unwrap()
}

fn input_of(net: &Net, o: ObjectId) -> PlaceId {
    let template = template_of(net, o).unwrap();
    let r = template.inputs[0];
    diagram::members(net, o)
        .into_iter()
        .find_map(|n| match n {
            Node::Place(p) if net.places[p.0 as usize].role == Some(r) => Some(p),
            _ => None,
        })
        .unwrap()
}

/// Where the cashier's place after the service lies, from its service.
fn done_from_serve(net: &Net, o: ObjectId) -> Vec2 {
    let serve = serve_of(net, o);
    let done = net
        .arcs
        .iter()
        .find(|a| a.transition == serve && a.direction == Direction::Output)
        .unwrap()
        .place;
    Node::Place(done).position(net) - Node::Transition(serve).position(net)
}

#[test]
fn a_turned_instance_keeps_its_centre_and_lies_on_the_grid() {
    let (mut net, cashier, _, _) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    let centre = |net: &Net| {
        let mut r = Rect::NOTHING;
        for n in diagram::nodes_within(net, second) {
            r.extend_with(n.position(net));
        }
        r.center()
    };
    let before = centre(&net);
    rotate(&mut net, second, 90.0);
    assert_eq!(done_from_serve(&net, second), Vec2::new(0.0, 80.0));
    let serve = serve_of(&net, second);
    assert_eq!(
        net.transitions[serve.0 as usize].orientation,
        Orientation::Horizontal
    );
    assert!((centre(&net) - before).length() <= GRID);
    // The first instance is as its template says.
    assert_eq!(done_from_serve(&net, cashier), Vec2::new(80.0, 0.0));

    rotate(&mut net, second, 72.0);
    assert_eq!(net.objects[second.0 as usize].rotation, 72.0);
    for n in diagram::nodes_within(&net, second) {
        let p = n.position(&net);
        assert_eq!(p, (p / GRID).round() * GRID);
    }
    // Deriving again changes nothing.
    let turned = net.clone();
    derive_all(&mut net);
    assert_eq!(net, turned);
    net.validate(&ArcKindRegistry::with_builtins()).unwrap();
}

#[test]
fn a_turned_instance_may_be_moved_by_any_step() {
    let (mut net, cashier, _, _) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(-300.0, 300.0)).unwrap();
    for degrees in [30.0, 90.0, 150.0, 270.0, 330.0] {
        rotate(&mut net, second, degrees);
        for step in [
            Vec2::new(10.0, 0.0),
            Vec2::new(0.0, -10.0),
            Vec2::new(3.5, 317.0),
        ] {
            for n in diagram::nodes_within(&net, second) {
                let p = n.position(&net);
                n.set_position(&mut net, p + step);
            }
            let moved = net.clone();
            derive_all(&mut net);
            assert_eq!(net, moved, "{degrees} {step:?}");
        }
    }
}

#[test]
fn a_node_moved_in_an_instance_moves_in_its_template() {
    let (mut net, cashier, _, _) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    rotate(&mut net, second, 90.0);

    // The whole instance moved: the template stays.
    let before = net.clone();
    for n in diagram::nodes_within(&net, cashier) {
        let p = n.position(&net);
        n.set_position(&mut net, p + Vec2::new(20.0, 40.0));
    }
    assert!(!adopt_moves(&mut net, &before));

    // One node moved: the template and every instance, each turned its own way.
    let before = net.clone();
    let serve = serve_of(&net, cashier);
    let done = Node::Transition(serve).position(&net) + done_from_serve(&net, cashier);
    let node = diagram::nodes_within(&net, cashier)
        .into_iter()
        .find(|n| matches!(n, Node::Place(_)) && n.position(&net) == done)
        .unwrap();
    node.set_position(&mut net, done + Vec2::new(40.0, 0.0));
    assert!(adopt_moves(&mut net, &before));
    assert_eq!(done_from_serve(&net, cashier), Vec2::new(120.0, 0.0));
    assert_eq!(done_from_serve(&net, second), Vec2::new(0.0, 120.0));
    let moved = net.clone();
    derive_all(&mut net);
    assert_eq!(net, moved);
    net.validate(&ArcKindRegistry::with_builtins()).unwrap();
}

#[test]
fn an_arc_bent_in_an_instance_bends_in_every_one_turned_its_way() {
    let (mut net, cashier, _, _) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    rotate(&mut net, second, 90.0);
    let arc_of = |net: &Net, o: ObjectId| {
        let serve = serve_of(net, o);
        (net.arcs.iter())
            .position(|a| a.transition == serve && a.direction == Direction::Output)
            .unwrap()
    };
    let (mine, other) = (arc_of(&net, cashier), arc_of(&net, second));
    let before = net.clone();
    net.arcs[mine].bends.objects = vec![[40.0, 30.0]];
    net.arcs[mine].bends.objects_ends.transition = Some([6.0, 15.0]);
    assert!(adopt_arcs(&mut net, &before));
    assert_eq!(net.arcs[other].bends.objects, [[-30.0, 40.0]]);
    let ends = net.arcs[other].bends.objects_ends;
    assert_eq!((ends.place, ends.transition), (None, Some([-15.0, 6.0])));
    let bent = net.clone();
    derive_all(&mut net);
    assert_eq!(net, bent);

    // A colour too, from any view.
    let before = net.clone();
    net.arcs[other].color = Some(petri_core::Rgb([200, 0, 0]));
    net.arcs[other].order = 3;
    net.view = petri_core::View::Net;
    let before = Net {
        view: net.view,
        ..before
    };
    assert!(adopt_arcs(&mut net, &before));
    net.view = petri_core::View::Objects;
    assert_eq!(net.arcs[mine].color, net.arcs[other].color);
    assert_eq!(net.arcs[mine].order, 3);
    assert_eq!(net.arcs[mine].bends, bent.arcs[mine].bends);
    let painted = net.clone();
    derive_all(&mut net);
    assert_eq!(net, painted);

    // In the view of the net it is that instance's own, and stays.
    net.arcs[mine].bends.net = Some(vec![[0.0, 50.0]]);
    derive_all(&mut net);
    assert_eq!(net.arcs[mine].bends.net, Some(vec![[0.0, 50.0]]));
    assert_eq!(net.arcs[other].bends.net, None);
}

#[test]
fn a_crossing_in_a_template_looks_alike_in_every_instance() {
    use petri_core::{CrossingStyle, LineId};
    let (mut net, cashier, _, _) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    let pattern = &mut net.templates[index].net;
    let lines = [0, 1].map(|i| LineId::from(&pattern.arcs[i]));
    pattern.set_crossing(lines, 0, Some(CrossingStyle::Plain));
    derive_all(&mut net);
    for instance in [cashier, second] {
        let serve = serve_of(&net, instance);
        let mut arcs: Vec<LineId> = (net.arcs.iter())
            .filter(|a| a.transition == serve)
            .map(LineId::from)
            .collect();
        arcs.sort_unstable();
        let mut found = Vec::new();
        for (i, &a) in arcs.iter().enumerate() {
            for &b in &arcs[i + 1..] {
                found.extend(crossing_look(&net, [a, b], 0).and_then(|l| l.style));
                assert_eq!(crossing_look(&net, [a, b], 1), None);
            }
        }
        assert_eq!(found, [CrossingStyle::Plain]);
    }
}

#[test]
fn a_place_of_an_instance_is_made_shared_in_the_template() {
    let (mut net, cashier, _, _) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    let own = |net: &Net| {
        (0..net.places.len())
            .map(diagram::place_id)
            .filter(|p| net.places[p.0 as usize].reference.is_none())
            .find(|p| net.places[p.0 as usize].object == Some(cashier))
            .unwrap()
    };
    let p = own(&net);
    for shared in [true, false] {
        assert!(set_template_shared(&mut net, cashier, p, shared));
        derive_all(&mut net);
        // Both instances, and nothing else.
        let marked = net.places.iter().filter(|p| p.shared).count();
        assert_eq!(marked, if shared { 2 } else { 0 });
    }
    // A place outside is of no template.
    let outside = net.add_place("Out", 0);
    assert!(!set_template_shared(&mut net, cashier, outside, true));
}

#[test]
fn a_name_is_placed_in_the_template_but_by_each_node_in_the_net() {
    use petri_core::{LabelPosition as L, View};
    let (mut net, cashier, _, _) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    let mine = Node::Transition(serve_of(&net, cashier));
    let other = Node::Transition(serve_of(&net, second));
    assert!(set_template_label(&mut net, cashier, mine, L::West));
    derive_all(&mut net);
    assert_eq!((mine.label(&net), other.label(&net)), (L::West, L::West));

    // The view of the net: only that node, and derived again it stays.
    crate::views::show(&mut net, View::Net);
    assert_eq!(mine.label(&net), L::West);
    mine.set_label(&mut net, L::North);
    derive_all(&mut net);
    assert_eq!((mine.label(&net), other.label(&net)), (L::North, L::West));
    crate::views::show(&mut net, View::Objects);
    assert_eq!(mine.label(&net), L::West);
}

#[test]
fn a_node_painted_in_an_instance_is_painted_in_every_one() {
    let (mut net, cashier, _, _) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    let mine = Node::Transition(serve_of(&net, cashier));
    let other = Node::Transition(serve_of(&net, second));
    let before = net.clone();
    let red = petri_core::NodeColors {
        outline: None,
        fill: Some(petri_core::Rgb([200, 0, 0])),
    };
    *mine.color_mut(&mut net) = red;
    assert!(adopt_arcs(&mut net, &before));
    derive_all(&mut net);
    assert_eq!((mine.color(&net), other.color(&net)), (red, red));

    // What a reference has no colour for is drawn in that of its place.
    let i = (0..net.places.len()).find(|&i| net.places[i].reference.is_some());
    let input = diagram::place_id(i.unwrap());
    let place = net.resolve(input);
    net.places[place.0 as usize].color = red;
    assert_eq!(net.place_color(input), red);
    let blue = Some(petri_core::Rgb([0, 0, 200]));
    net.places[input.0 as usize].color.outline = blue;
    let drawn = net.place_color(input);
    assert_eq!((drawn.outline, drawn.fill), (blue, red.fill));
}

#[test]
fn an_edit_of_an_instance_itself_is_undone() {
    let (mut net, cashier, ..) = bank();
    from_object(&mut net, cashier).unwrap();
    let before = net.clone();
    let serve = serve_of(&net, cashier);
    net.transitions[serve.0 as usize].priority = 9;
    let stray = add_place(&mut net, Pos2::ZERO);
    stray.set_object(&mut net, Some(cashier));
    let removed = derive_all(&mut net);
    assert_eq!(removed.places.len(), 1);
    assert_eq!(net, before);
}
