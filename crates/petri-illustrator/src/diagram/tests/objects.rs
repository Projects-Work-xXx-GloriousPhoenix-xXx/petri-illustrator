//! Petri objects of the diagram.

use super::super::arcs::{arc_paths, connect};
use super::super::checks::{object_priority_decides, priority_decides};
use super::super::editing::{add_place, add_transition, delete_all};
use super::super::frames::frames;
use super::super::objects::{
    Link, add_reference, duplicate_object, group, link, make_object, object_at,
};
use super::super::{
    FRAME_GRID, Node, Selection, members, node_at, nodes_within, selected_nodes, transition_id,
};
use eframe::egui::{Pos2, Rect, Vec2};
use petri_core::{Net, ObjectId, PlaceId};

/// A source object with a queue, and a server object using it through a reference.
fn shop() -> (Net, ObjectId, ObjectId, PlaceId, PlaceId) {
    let mut net = Net::new("shop");
    let queue = add_place(&mut net, Pos2::new(0.0, 0.0));
    let make = add_transition(&mut net, Pos2::new(-60.0, 0.0));
    let source = make_object(&mut net, &[queue, make]);
    let Node::Place(queue) = queue else {
        unreachable!()
    };
    let serve = add_transition(&mut net, Pos2::new(300.0, 0.0));
    let server = make_object(&mut net, &[serve]);
    let reference = add_reference(&mut net, queue, Some(server));
    connect(&mut net, Node::Place(reference), serve, "standard");
    (net, source, server, queue, reference)
}

#[test]
fn objects_get_frames_and_free_names() {
    let (net, source, server, ..) = shop();
    assert_eq!(net.objects[source.0 as usize].name, "Object1");
    assert_eq!(net.objects[server.0 as usize].name, "Object2");
    let frames = frames(&net);
    assert_eq!(frames.len(), 2);
    let title = frames[0].title.center();
    assert_eq!(object_at(&frames, title), Some(source));
    assert_eq!(object_at(&frames, frames[0].rect.center()), None);
}

#[test]
fn a_reference_is_placed_in_its_object_and_named_after_its_place() {
    let (net, _, server, queue, reference) = shop();
    let r = &net.places[reference.0 as usize];
    assert_eq!((r.reference, r.object), (Some(queue), Some(server)));
    assert!(r.position[0] > 300.0);
    assert_eq!(Node::Place(reference).name(&net), "P1");
}

#[test]
fn duplicating_an_object_keeps_references_to_other_objects() {
    let (mut net, _, server, queue, _) = shop();
    let copy = duplicate_object(&mut net, server, Vec2::new(0.0, 200.0)).unwrap();
    assert_eq!(net.objects[copy.0 as usize].name, "Object3");
    let members = members(&net, copy);
    assert_eq!(members.len(), 2);
    let copied_reference = members
        .iter()
        .find_map(|n| match n {
            Node::Place(p) => Some(*p),
            Node::Transition(_) => None,
        })
        .unwrap();
    assert_eq!(
        net.places[copied_reference.0 as usize].reference,
        Some(queue)
    );
    assert_eq!(net.arcs.len(), 2);
    net.validate(&petri_core::ArcKindRegistry::with_builtins())
        .unwrap();
}

#[test]
fn deleting_an_object_deletes_its_nodes_and_the_references_to_them() {
    let (mut net, source, server, ..) = shop();
    delete_all(&mut net, &[Selection::Object(source)]);
    assert_eq!(net.objects.len(), 1);
    assert_eq!(net.objects[0].name, "Object2");
    // The queue, its maker and the reference to the queue are gone; the server stays.
    assert!(net.places.is_empty());
    assert_eq!(net.transitions.len(), 1);
    assert_eq!(net.transitions[0].object, Some(ObjectId(0)));
    assert!(net.arcs.is_empty());
    let _ = server;
}

#[test]
fn a_folded_object_hides_its_nodes_and_inner_arcs() {
    let (mut net, _, server, ..) = shop();
    net.objects[server.0 as usize].collapsed = true;
    let serve = Node::Transition(transition_id(1));
    assert!(!serve.visible(&net));
    assert_eq!(node_at(&net, serve.position(&net), 1.0), None);
    // The arc from the reference to the transition is inside the folded object.
    assert!(arc_paths(&net)[0].points.is_empty());
}

#[test]
fn a_frame_holds_the_frames_inside_it_and_a_folded_one_hides_them() {
    let mut net = Net::new("nested");
    let bank = net.add_object("Bank", 0);
    let cashier = net.add_object("Cashier", 0);
    net.objects[cashier.0 as usize].parent = Some(bank);
    let queue = net.add_place("Queue", 1);
    net.places[queue.0 as usize].position = [0.0, 0.0];
    net.places[queue.0 as usize].object = Some(bank);
    let serve = net.add_transition("Serve", 0);
    net.transitions[serve.0 as usize].position = [200.0, 0.0];
    net.transitions[serve.0 as usize].object = Some(cashier);
    net.add_input(queue, serve, 1, "standard");

    let frames = frames(&net);
    assert_eq!(frames.len(), 2);
    // The outer one first, so the inner one is drawn on top of it.
    let (outer, inner) = (frames[0], frames[1]);
    assert_eq!((outer.object, inner.object), (bank, cashier));
    assert!(outer.rect.contains_rect(inner.rect.union(inner.title)));
    assert_eq!(nodes_within(&net, bank).len(), 2);
    assert_eq!(members(&net, bank), vec![Node::Place(queue)]);
    assert_eq!(
        selected_nodes(&net, &[Selection::Object(bank)]).len(),
        2,
        "selecting the bank takes the cashier's nodes too"
    );

    // Folded, the bank is one box: the cashier's frame and nodes are inside it.
    net.objects[bank.0 as usize].collapsed = true;
    let frames = crate::diagram::frames(&net);
    assert_eq!(frames.len(), 1);
    assert!(frames[0].collapsed);
    assert!(!Node::Transition(serve).visible(&net));
    assert_eq!(Node::Transition(serve).folded_into(&net), Some(bank));
    // Folding the cashier too changes nothing: the outermost fold wins.
    net.objects[cashier.0 as usize].collapsed = true;
    assert_eq!(Node::Transition(serve).folded_into(&net), Some(bank));
    assert_eq!(crate::diagram::frames(&net).len(), 1);
    // Only the cashier folded: the bank's frame holds the cashier's box.
    net.objects[bank.0 as usize].collapsed = false;
    let frames = crate::diagram::frames(&net);
    assert_eq!(frames.len(), 2);
    assert!(frames[1].collapsed && !frames[0].collapsed);
    assert!(frames[0].rect.contains_rect(frames[1].rect));
    assert!(Node::Place(queue).visible(&net));
    assert!(!Node::Transition(serve).visible(&net));
}

/// A bank: a hall with a queue, and a cashier in the hall serving from it.
fn bank() -> (Net, ObjectId, ObjectId) {
    let mut net = Net::new("bank");
    let hall = net.add_object("Hall", 0);
    let cashier = net.add_object("Cashier", 2);
    net.objects[cashier.0 as usize].parent = Some(hall);
    let queue = net.add_place("Queue", 1);
    net.places[queue.0 as usize].object = Some(hall);
    let reference = net.add_place("Queue", 0);
    net.places[reference.0 as usize].reference = Some(queue);
    net.places[reference.0 as usize].object = Some(cashier);
    let serve = net.add_transition("Serve", 0);
    net.transitions[serve.0 as usize].object = Some(cashier);
    net.add_input(reference, serve, 1, "standard");
    (net, hall, cashier)
}

#[test]
fn grouping_objects_nests_them_where_they_were() {
    let (mut net, hall, cashier) = bank();
    // A second cashier beside the first, and both grouped: the group is in the hall.
    let other = duplicate_object(&mut net, cashier, Vec2::new(0.0, 100.0)).unwrap();
    assert_eq!(net.objects[other.0 as usize].parent, Some(hall));
    let counter = group(&mut net, &[cashier, other], &[]);
    assert_eq!(net.objects[counter.0 as usize].parent, Some(hall));
    assert_eq!(net.objects[cashier.0 as usize].parent, Some(counter));
    assert_eq!(net.objects[other.0 as usize].parent, Some(counter));
    assert_eq!(net.object_path(cashier), "Hall.Object1.Cashier");
    // The hall's queue and its counter: the new object is at the top level.
    let queue = Node::Place(PlaceId(0));
    let both = group(&mut net, &[counter], &[queue]);
    assert_eq!(net.objects[both.0 as usize].parent, Some(hall));
    // An object cannot go inside what lies inside it.
    let outer = group(&mut net, &[hall], &[]);
    assert_eq!(net.objects[outer.0 as usize].parent, None);
    assert!(net.within(cashier, outer));
    net.validate(&petri_core::ArcKindRegistry::with_builtins())
        .unwrap();
}

#[test]
fn a_copy_takes_the_objects_inside_and_its_own_links() {
    let (mut net, hall, cashier) = bank();
    let copy = duplicate_object(&mut net, hall, Vec2::new(300.0, 0.0)).unwrap();
    assert_eq!(net.objects.len(), 4);
    assert_eq!(net.objects[copy.0 as usize].parent, None);
    let inner = net.children(Some(copy));
    assert_eq!(inner.len(), 1);
    assert_eq!(net.objects[inner[0].0 as usize].name, "Cashier");
    assert_eq!(net.objects[inner[0].0 as usize].priority, 2);
    assert_eq!(nodes_within(&net, copy).len(), 3);
    // The copied cashier takes from the copied queue, not the original one.
    let reference = members(&net, inner[0])
        .into_iter()
        .find_map(|n| match n {
            Node::Place(p) if net.places[p.0 as usize].reference.is_some() => Some(p),
            _ => None,
        })
        .unwrap();
    let target = net.resolve(reference);
    assert_eq!(Node::Place(target).object(&net), Some(copy));
    assert_eq!(nodes_within(&net, hall).len(), 3);
    let _ = cashier;
}

#[test]
fn deleting_an_object_deletes_what_is_inside() {
    let (mut net, hall, _) = bank();
    net.add_place("Outside", 0);
    delete_all(&mut net, &[Selection::Object(hall)]);
    assert!(net.objects.is_empty());
    assert_eq!(net.places.len(), 1);
    assert!(net.transitions.is_empty());
}

#[test]
fn frames_and_boxes_lie_on_the_grid() {
    let (mut net, source, ..) = shop();
    let on_grid = |r: Rect| {
        [r.min.x, r.min.y, r.max.x, r.max.y]
            .iter()
            .all(|v| (v / FRAME_GRID).fract() == 0.0)
    };
    assert!(
        frames(&net)
            .iter()
            .all(|f| on_grid(f.rect) && on_grid(f.title))
    );
    net.objects[source.0 as usize].collapsed = true;
    assert!(frames(&net).iter().all(|f| on_grid(f.rect)));
}

#[test]
fn a_folded_object_shows_its_linked_places_as_ports_facing_their_links() {
    let (mut net, source, server, queue, reference) = shop();
    let ports = |net: &Net| crate::links::drawing(net, &frames(net)).ports;
    assert!(ports(&net).is_empty());
    net.objects[server.0 as usize].collapsed = true;
    let ports_now = ports(&net);
    assert_eq!(ports_now.len(), 1);
    // The reference, on the left of the box: its place is to the left.
    assert_eq!(ports_now[0].place, reference);
    assert_eq!(ports_now[0].outward, -Vec2::X);
    net.objects[source.0 as usize].collapsed = true;
    let frames = frames(&net);
    let ports = ports(&net);
    assert_eq!(ports.len(), 2);
    let queue_port = ports.iter().find(|p| p.place == queue).unwrap();
    assert_eq!(queue_port.outward, Vec2::X);
    assert_eq!(queue_port.at.x, frames[0].rect.max.x);
}

#[test]
fn an_objects_priority_decides_before_those_of_its_transitions() {
    let (mut net, source, server, queue, reference) = shop();
    let own = net.add_transition("Other", 5);
    Node::Transition(own).set_object(&mut net, Some(source));
    net.add_input(queue, own, 1, "standard");
    let takes = net.add_transition("Take", 1);
    Node::Transition(takes).set_object(&mut net, Some(server));
    net.add_input(reference, takes, 1, "standard");
    assert!(priority_decides(&net, own));
    assert!(!object_priority_decides(&net, source));
    net.objects[server.0 as usize].priority = 1;
    assert!(object_priority_decides(&net, source) && object_priority_decides(&net, server));
    assert!(net.object_priority(takes) > net.object_priority(own));
}

#[test]
fn a_line_between_places_links_the_reference_among_them() {
    let mut net = Net::new("links");
    let Node::Place(a) = add_place(&mut net, Pos2::ZERO) else {
        unreachable!()
    };
    let Node::Place(b) = add_place(&mut net, Pos2::ZERO) else {
        unreachable!()
    };
    // Both outside objects: not joined.
    assert_eq!(link(&mut net, a, b), Link::BothReal);
    let r = add_reference(&mut net, a, None);
    assert_eq!(link(&mut net, r, a), Link::Already);
    assert_eq!(
        link(&mut net, b, r),
        Link::Linked {
            reference: r,
            place: b
        }
    );
    assert_eq!(net.resolve(r), b);
    // From a reference to another reference: to the place that one stands for.
    let s = add_reference(&mut net, a, None);
    assert_eq!(
        link(&mut net, s, r),
        Link::Linked {
            reference: s,
            place: b
        }
    );
}

#[test]
fn a_priority_decides_where_transitions_of_other_priorities_take_the_same_place() {
    let mut net = Net::new("conflict");
    let position = net.add_place("Position", 0);
    let free = net.add_place("Free", 1);
    let process = net.add_transition("Processing", 1);
    let moving = net.add_transition("Moving", 0);
    let other = net.add_transition("Other", 0);
    net.add_input(position, process, 1, "standard");
    net.add_input(free, process, 1, "standard");
    net.add_input(position, moving, 1, "standard");
    net.add_input(free, other, 1, "information");
    assert!(priority_decides(&net, moving));
    assert!(priority_decides(&net, process));
    // Only reading Free: no conflict.
    assert!(!priority_decides(&net, other));
    // Equal priorities: nothing to decide.
    net.transitions[process.0 as usize].priority = 0;
    assert!(!priority_decides(&net, moving));
}

#[test]
fn a_line_between_places_of_different_objects_joins_them() {
    let mut net = Net::new("join");
    let one = net.add_object("Object1", 0);
    let two = net.add_object("Object2", 0);
    let place = |net: &mut Net, name: &str, object, tokens| {
        let p = net.add_place(name, tokens);
        net.places[p.0 as usize].object = Some(object);
        p
    };
    let income = place(&mut net, "Income", one, 2);
    let position = place(&mut net, "Position 1", two, 0);
    let elsewhere = add_reference(&mut net, income, Some(two));
    assert_eq!(
        link(&mut net, income, position),
        Link::Joined {
            reference: income,
            place: position
        }
    );
    // One place, called in each object as before, with the tokens.
    assert_eq!(net.resolve(income), position);
    assert_eq!(net.place_name(income), "Income");
    assert_eq!(net.place_name(position), "Position 1");
    assert_eq!(net.places[position.0 as usize].initial_tokens, 2);
    assert_eq!(net.places[income.0 as usize].initial_tokens, 0);
    // What stood for it stands for the joined place.
    assert_eq!(net.resolve(elsewhere), position);

    // Both with tokens: refused; in one object: refused.
    let a = place(&mut net, "A", one, 1);
    let b = place(&mut net, "B", two, 1);
    assert_eq!(link(&mut net, a, b), Link::BothMarked);
    let c = place(&mut net, "C", one, 0);
    assert_eq!(link(&mut net, a, c), Link::BothReal);
    assert_eq!(net.places[a.0 as usize].reference, None);
}

#[test]
fn a_frame_has_room_for_all_that_is_written_under_a_transition() {
    let mut net = Net::new("");
    let o = net.add_object("", 0);
    let [a, b] = [0.0, 200.0].map(|x| {
        let p = net.add_place("", 0);
        net.places[p.0 as usize].position = [x, 0.0];
        net.places[p.0 as usize].object = Some(o);
        p
    });
    let t = net.add_transition("Serve", 0);
    net.add_input(a, t, 1, "standard");
    net.add_output(t, b, 1);
    let serve = &mut net.transitions[t.0 as usize];
    serve.position = [100.0, 0.0];
    serve.object = Some(o);
    serve.delay = petri_core::Delay::Exponential { mean: 2.0 };
    let bottom = |net: &Net| frames(net)[0].rect.bottom();
    let usual = bottom(&net);
    let own = petri_core::ColourValues {
        priority: Some(1),
        ..petri_core::ColourValues::default()
    };
    let serve = &mut net.transitions[t.0 as usize];
    serve.by_colour.insert("red".into(), own);
    assert_eq!(bottom(&net), usual + 20.0);
    net.transitions[t.0 as usize].label = petri_core::LabelPosition::East;
    assert_eq!(bottom(&net), usual, "beside it there is room");
}
