//! Tests of [`super`].

use super::*;

/// Bank ×2 with a cashier ×3 inside: one queue outside, a till of each bank, a token of each
/// cashier.
#[test]
fn a_place_is_copied_with_the_objects_around_all_it_is_joined_with() {
    let mut net = Net::new("n");
    let bank = net.add_object("Bank", 0);
    let cashier = net.add_object("Cashier", 0);
    net.objects[cashier.0 as usize].parent = Some(bank);
    net.objects[bank.0 as usize].count = 2;
    net.objects[cashier.0 as usize].count = 3;
    let queue = net.add_place("Queue", 7);
    let till = net.add_place("Till", 1);
    net.places[till.0 as usize].object = Some(bank);
    let free = net.add_place("Free", 1);
    net.places[free.0 as usize].object = Some(cashier);
    let mut references = Vec::new();
    for place in [queue, till] {
        let r = net.add_place("", 0);
        net.places[r.0 as usize].reference = Some(place);
        net.places[r.0 as usize].object = Some(cashier);
        references.push(r);
    }
    let serve = net.add_transition("Serve", 0);
    net.transitions[serve.0 as usize].object = Some(cashier);
    for place in [references[0], references[1], free] {
        net.add_input(place, serve, 1, "standard");
    }
    net.add_output(serve, free, 1);

    let full = expand(&net).unwrap();
    assert_eq!(full.places.first, [0, 1, 3, 9, 10, 11]);
    assert_eq!(full.transitions.first, [0, 6]);
    assert_eq!(full.net.arcs.len(), 4 * 6);
    let places_of = |t: u32| -> Vec<u32> {
        (full.net.arcs.iter())
            .filter(|a| a.transition.0 == t)
            .map(|a| a.place.0)
            .collect()
    };
    assert_eq!(places_of(0), [0, 1, 3, 3]);
    assert_eq!(places_of(2), [0, 1, 5, 5]);
    assert_eq!(places_of(3), [0, 2, 6, 6]);
    assert_eq!(places_of(5), [0, 2, 8, 8]);
    assert_eq!(full.transitions.number(4), Some(5));
    assert_eq!(full.places.number(0), None);
    // The third cashier of the second bank, that bank's till, and the one queue.
    let chosen = |o: ObjectId| if o == bank { 1 } else { 2 };
    assert_eq!(full.transitions.within(0, &chosen), Some(5));
    assert_eq!(full.places.within(2, &chosen), Some(8));
    assert_eq!(full.places.within(1, &chosen), Some(2));
    assert_eq!(full.places.within(0, &chosen), Some(0));
    assert_eq!(full.transitions.within(0, &|_| 99), Some(5));

    // The same model with the shared places drawn inside the objects that use them.
    net.objects[bank.0 as usize].count = u32::MAX;
    assert!(expand(&net).is_none());
}

/// Desk ×3 inside a bank ×2: each desk serves at its own speed, takes from the one queue and
/// puts into a tray of its own, one of the bank's or one outside it.
#[test]
fn copies_have_values_and_links_of_their_own() {
    use petri_core::{Delay, ParameterTarget, ParameterValue, Template};
    let mut net = Net::new("n");
    let bank = net.add_object("Bank", 0);
    let desk = net.add_object("Desk", 0);
    net.objects[desk.0 as usize].parent = Some(bank);
    net.objects[bank.0 as usize].count = 2;
    net.objects[desk.0 as usize].count = 3;
    let [queue, north, south] = ["Queue", "North", "South"].map(|n| net.add_place(n, 0));
    net.places[south.0 as usize].object = Some(bank);
    let free = net.add_place("Free", 1);
    let input = net.add_place("", 0);
    let output = net.add_place("", 0);
    for (role, p) in [(0, free), (1, input), (2, output)] {
        net.places[p.0 as usize].object = Some(desk);
        net.places[p.0 as usize].role = Some(role);
    }
    net.places[input.0 as usize].reference = Some(queue);
    net.places[output.0 as usize].reference = Some(north);
    // A place inside the desk itself is no place to link its copies to.
    net.places[output.0 as usize].copy_references = vec![None, Some(south), Some(free)];
    let serve = net.add_transition("Serve", 0);
    net.transitions[serve.0 as usize].object = Some(desk);
    net.transitions[serve.0 as usize].role = Some(3);
    net.add_input(input, serve, 1, "standard");
    net.add_input(free, serve, 1, "standard");
    net.add_output(serve, output, 1);
    let parameter = |name: &str, target| petri_core::Parameter {
        name: name.to_owned(),
        target,
        objects: Vec::new(),
    };
    net.templates.push(Template {
        name: "Desk".to_owned(),
        parameters: vec![
            parameter("t", ParameterTarget::Delay { transition: 3 }),
            parameter("free", ParameterTarget::Tokens { place: 0 }),
            parameter(
                "out",
                ParameterTarget::Weight {
                    place: 2,
                    transition: 3,
                    direction: petri_core::Direction::Output,
                },
            ),
        ],
        ..Template::default()
    });
    let own = |name: &str, value| (name.to_owned(), value);
    let o = &mut net.objects[desk.0 as usize];
    o.template = Some("Desk".to_owned());
    let slow = Delay::Constant { value: 5.0 };
    o.copies = vec![
        [own("t", ParameterValue::Delay(slow.clone()))].into(),
        [own("free", ParameterValue::Tokens(4))].into(),
        [own("out", ParameterValue::Number(7))].into(),
        // Past the count: not used.
        [own("free", ParameterValue::Tokens(9))].into(),
    ];
    let registry = petri_core::ArcKindRegistry::with_builtins();
    net.validate(&registry).unwrap();

    let full = expand(&net).unwrap();
    // One queue and one North, two Souths, six desks.
    let all = |p: PlaceId| full.places.copies(p.0 as usize);
    assert_eq!([queue, north, south].map(|p| all(p).len()), [1, 1, 2]);
    let slow_ones: Vec<bool> = (full.net.transitions.iter())
        .map(|t| t.delay == slow)
        .collect();
    assert_eq!(slow_ones, [true, false, false, true, false, false]);
    let tokens: Vec<u64> = (all(free))
        .map(|p| full.net.places[p].initial_tokens)
        .collect();
    assert_eq!(tokens, [1, 4, 1, 1, 4, 1]);
    let out: Vec<(usize, i64)> = (full.net.arcs.iter())
        .filter(|a| a.direction == petri_core::Direction::Output)
        .map(|a| (a.place.0 as usize, a.weight))
        .collect();
    let (n, s) = (all(north).start, all(south).start);
    assert_eq!(out, [(n, 1), (s, 1), (n, 7), (n, 1), (s + 1, 1), (n, 7)]);
    full.net.validate(&registry).unwrap();

    net.objects[desk.0 as usize].copies[0].insert("out".to_owned(), ParameterValue::Number(-1));
    assert!(net.validate(&registry).is_err());
    // As one object it has what it has by itself.
    net.objects[desk.0 as usize].count = 1;
    net.validate(&registry).unwrap();
    let one = expand(&net).unwrap();
    assert!(one.net.transitions.iter().all(|t| t.delay != slow));
}

/// A buffer drawn in a port ×4 as one for all the copies: as a place outside it would be,
/// also when the ports are in a node ×2, which has a buffer of its own in each copy.
#[test]
fn a_shared_place_is_one_for_all_the_copies() {
    let mut net = Net::new("n");
    let node = net.add_object("Node", 0);
    let port = net.add_object("Port", 0);
    net.objects[port.0 as usize].parent = Some(node);
    net.objects[port.0 as usize].count = 4;
    let ready = net.add_place("Ready", 1);
    let buffer = net.add_place("Buffer", 3);
    let send = net.add_transition("Send", 0);
    for p in [ready, buffer] {
        net.places[p.0 as usize].object = Some(port);
    }
    net.transitions[send.0 as usize].object = Some(port);
    net.add_input(ready, send, 1, "standard");
    net.add_input(buffer, send, 1, "standard");
    net.add_output(send, buffer, 1);
    let count = |net: &Net, p: PlaceId| expand(net).unwrap().places.copies(p.0 as usize).len();
    assert_eq!(count(&net, buffer), 4);
    net.places[buffer.0 as usize].shared = true;
    assert_eq!((count(&net, ready), count(&net, buffer)), (4, 1));
    net.objects[node.0 as usize].count = 2;
    assert_eq!((count(&net, ready), count(&net, buffer)), (8, 2));
    // The ports of a node take from its own buffer.
    let full = expand(&net).unwrap();
    let first = full.places.copies(buffer.0 as usize).start;
    let from: Vec<usize> = (full.net.arcs.iter())
        .filter(|a| a.direction == petri_core::Direction::Output)
        .map(|a| a.place.0 as usize - first)
        .collect();
    assert_eq!(from, [0, 0, 0, 0, 1, 1, 1, 1]);
}

/// A place in the counted object that another object refers to is one for all copies too.
#[test]
fn it_does_not_matter_on_which_side_a_shared_place_is_drawn() {
    let mut net = Net::new("n");
    let camera = net.add_object("Camera", 0);
    let server = net.add_object("Server", 0);
    net.objects[camera.0 as usize].count = 200;
    let frames = net.add_place("Frames", 0);
    net.places[frames.0 as usize].object = Some(camera);
    let own = net.add_place("Own", 1);
    net.places[own.0 as usize].object = Some(camera);
    let reference = net.add_place("", 0);
    net.places[reference.0 as usize].reference = Some(frames);
    net.places[reference.0 as usize].object = Some(server);
    let full = expand(&net).unwrap();
    assert_eq!(full.places.copies(0).len(), 1);
    assert_eq!(full.places.copies(1).len(), 200);
}

/// A leg ×3 whose end is the start of the next one, in a town ×2.
#[test]
fn copies_follow_each_other_in_a_ring() {
    let mut net = Net::new("n");
    let town = net.add_object("Town", 0);
    let leg = net.add_object("Leg", 0);
    net.objects[leg.0 as usize].parent = Some(town);
    let start = net.add_place("Start", 1);
    let end = net.add_place("End", 0);
    let away = net.add_place("Away", 0);
    let ride = net.add_transition("Ride", 0);
    for p in [start, end] {
        net.places[p.0 as usize].object = Some(leg);
    }
    net.transitions[ride.0 as usize].object = Some(leg);
    net.places[end.0 as usize].reference = Some(start);
    net.places[end.0 as usize].next_copy = true;
    net.add_input(start, ride, 1, "standard");
    net.add_output(ride, end, 1);
    // Alone it goes round itself.
    assert_eq!(net.next_copy_of(end), None);
    let ends = |net: &Net| -> Vec<usize> {
        let full = expand(net).unwrap();
        let first = full.places.copies(start.0 as usize).start;
        let out = |a: &&Arc| a.direction == petri_core::Direction::Output;
        (full.net.arcs.iter().filter(out))
            .map(|a| a.place.0 as usize - first)
            .collect()
    };
    assert_eq!(ends(&net), [0]);

    net.objects[leg.0 as usize].count = 3;
    assert_eq!(net.next_copy_of(end), Some(leg));
    assert_eq!(ends(&net), [1, 2, 0]);
    net.objects[town.0 as usize].count = 2;
    assert_eq!(ends(&net), [1, 2, 0, 4, 5, 3]);
    let full = expand(&net).unwrap();
    assert!(full.net.places.iter().all(|p| !p.next_copy));

    // The last copy leads out: a chain.
    net.objects[town.0 as usize].count = 1;
    net.places[end.0 as usize].copy_references = vec![None, None, Some(away)];
    let full = expand(&net).unwrap();
    let away = full.places.copies(away.0 as usize).start;
    let last = full
        .net
        .arcs
        .iter()
        .rfind(|a| a.direction == petri_core::Direction::Output);
    assert_eq!(last.map(|a| a.place.0 as usize), Some(away));
    assert_eq!(ends(&net)[..2], [1, 2]);
}
