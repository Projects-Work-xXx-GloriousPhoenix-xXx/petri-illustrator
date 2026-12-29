//! Tests of [`super`].

use super::convert::convert;
use super::values::common_names;
use super::{Problem, find};
use crate::diagram::Node;
use crate::{diagram, templates};
use eframe::egui::Vec2;
use petri_core::{Arc, ArcKindRegistry, Delay, Direction, Net, PlaceId, TransitionId, View};

fn arc(net: &mut Net, p: PlaceId, t: TransitionId, direction: Direction) {
    net.arcs.push(Arc {
        colours: petri_core::ArcColours::default(),
        place: p,
        transition: t,
        direction,
        weight: 1,
        kind: "standard".to_owned(),
        number: None,
        weight_symbol: None,
        bends: petri_core::ArcBends::default(),
        color: None,
        order: 0,
    });
}

/// Arrivals into one queue, `n` cashiers taking from it, each with its own free place, delay
/// and number of clerks, all putting into Done.
pub(crate) fn shop(n: usize) -> Net {
    let mut net = Net::new("Shop");
    let source = net.add_place("Source", 1);
    let queue = net.add_place("Queue", 0);
    let done = net.add_place("Done", 0);
    let arrive = net.add_transition("Arrive", 0);
    net.transitions[0].delay = Delay::Exponential { mean: 1.0 };
    net.places[queue.0 as usize].position = [300.0, 200.0];
    net.places[done.0 as usize].position = [700.0, 200.0];
    net.transitions[0].position = [150.0, 200.0];
    arc(&mut net, source, arrive, Direction::Input);
    arc(&mut net, source, arrive, Direction::Output);
    arc(&mut net, queue, arrive, Direction::Output);
    for i in 0..n {
        #[allow(clippy::cast_precision_loss)]
        let (k, y) = (i as f64 + 1.0, i as f32 * 150.0);
        let free = net.add_place(format!("Free {}", i + 1), i as u64 + 1);
        let serve = net.add_transition(format!("Serve {}", i + 1), 0);
        net.transitions[serve.0 as usize].delay = Delay::Exponential { mean: k };
        net.transitions[serve.0 as usize].position = [500.0, y];
        net.places[free.0 as usize].position = [500.0, y + 70.0];
        arc(&mut net, queue, serve, Direction::Input);
        arc(&mut net, free, serve, Direction::Input);
        arc(&mut net, free, serve, Direction::Output);
        arc(&mut net, done, serve, Direction::Output);
    }
    net.views = vec![View::Net];
    net.view = View::Net;
    net
}

pub(crate) fn cashier(net: &Net, i: usize) -> Vec<Node> {
    let name = |p: &str| format!("{p} {i}");
    let t = net.transitions.iter().position(|t| t.name == name("Serve"));
    let p = net.places.iter().position(|p| p.name == name("Free"));
    vec![
        Node::Transition(diagram::transition_id(t.unwrap())),
        Node::Place(diagram::place_id(p.unwrap())),
    ]
}

/// Every arc between real places, and every number: what the net does.
pub(crate) fn meaning(net: &Net) -> (Vec<String>, Vec<String>) {
    let mut arcs: Vec<String> = net
        .arcs
        .iter()
        .map(|a| {
            let p = net.resolve(a.place);
            format!(
                "{p:?} {:?} {:?} {} {}",
                a.transition, a.direction, a.kind, a.weight
            )
        })
        .collect();
    arcs.sort();
    let numbers = (net.transitions.iter())
        .map(|t| format!("{:?} {} {:?}", t.delay, t.priority, t.channels))
        .chain(
            (net.places.iter().filter(|p| p.reference.is_none()))
                .map(|p| p.initial_tokens.to_string()),
        )
        .collect();
    (arcs, numbers)
}

#[test]
fn equal_parts_are_found_whatever_their_numbers() {
    let net = shop(3);
    let found = find(&net, &cashier(&net, 2)).unwrap();
    assert_eq!(found.parts.len(), 3);
    assert_eq!(found.sample, 1, "in the order they lie");
    let ticks = [true; 3];
    // Queue and Done were not selected; each cashier has its own Free.
    assert_eq!(found.outside().iter().filter(|o| **o).count(), 2);
    assert_eq!(
        found.varying_names(&net, &ticks),
        ["Serve: delay", "Free: tokens"]
    );
    // The arrivals have another shape.
    let arrive = [Node::Transition(TransitionId(0)), Node::Place(PlaceId(0))];
    assert_eq!(find(&net, &arrive).unwrap().parts.len(), 1);
}

#[test]
fn another_kind_or_direction_is_another_part() {
    for change in 0..2 {
        let mut net = shop(2);
        let last = net.arcs.len() - 1;
        match change {
            0 => net.arcs[last - 3].kind = "information".to_owned(),
            _ => net.arcs[last].direction = Direction::Input,
        }
        let found = find(&net, &cashier(&net, 1)).unwrap();
        assert_eq!(found.parts.len(), 1, "{change}");
    }
}

#[test]
fn another_probability_becomes_a_parameter() {
    let mut net = shop(2);
    net.transitions[2].probability = 0.5;
    let found = find(&net, &cashier(&net, 1)).unwrap();
    assert_eq!(found.parts.len(), 2);
    let names = found.varying_names(&net, &[true; 2]);
    assert!(
        names.contains(&"Serve: probability".to_owned()),
        "{names:?}"
    );
}

#[test]
fn what_is_no_sample_is_said() {
    let mut net = shop(2);
    let queue = [Node::Place(PlaceId(1))];
    assert_eq!(find(&net, &queue), Err(Problem::NoTransitions));
    let far = [cashier(&net, 1), vec![Node::Place(PlaceId(0))]].concat();
    assert_eq!(find(&net, &far), Err(Problem::Apart));
    let mine = cashier(&net, 1);
    diagram::make_object(&mut net, &mine);
    assert_eq!(find(&net, &mine), Err(Problem::InObject));
    // Those in an object already are not found again.
    assert_eq!(find(&net, &cashier(&net, 2)).unwrap().parts.len(), 1);
}

#[test]
fn objects_made_of_repeats_keep_the_net_as_it_was() {
    let before = shop(3);
    let mut net = before.clone();
    net.arcs[3].bends.net = Some(vec![[400.0, 50.0]]);
    let found = find(&net, &cashier(&net, 2)).unwrap();
    let objects = convert(&mut net, &found, &[true; 3], "Cashier");

    assert_eq!(meaning(&net), meaning(&before));
    let names: Vec<&str> = net.objects.iter().map(|o| o.name.as_str()).collect();
    assert_eq!(objects.len(), 3);
    for name in ["Cashier 1", "Cashier 2", "Cashier 3"] {
        assert!(names.contains(&name), "{names:?}");
    }
    assert_eq!(net.templates.len(), 1);
    assert_eq!(net.templates[0].name, "Cashier");
    assert_eq!(net.templates[0].parameters.len(), 2);
    assert_eq!(net.templates[0].inputs.len(), 2);
    let registry = ArcKindRegistry::with_builtins();
    assert_eq!(net.validate(&registry), before.validate(&registry));
    // Each is an object of its own, called without the numbers.
    for &o in &objects {
        let nodes = diagram::object_nodes(&net, o);
        assert_eq!(nodes.len(), 4);
        let registry = ArcKindRegistry::with_builtins();
        assert!(diagram::unfinished(&net, &registry, &nodes).is_empty());
    }
    assert_eq!(net.transitions[1].name, "Serve");
    // No arc goes from an object to another's place.
    for a in &net.arcs {
        assert_eq!(
            net.places[a.place.0 as usize].object,
            net.transitions[a.transition.0 as usize].object
        );
    }
    // The template says just what is there.
    let mut again = net.clone();
    assert!(templates::derive_all(&mut again).is_empty());
    assert_eq!(meaning(&again), meaning(&net));
    // The drawing of the net is as it was.
    crate::views::show(&mut net, View::Net);
    for n in diagram::nodes(&before) {
        assert_eq!(n.position(&net), n.position(&before));
    }
    assert!(
        net.arcs
            .iter()
            .any(|a| a.bends.net == Some(vec![[400.0, 50.0]]))
    );
}

#[test]
fn the_frame_of_a_part_holds_its_names() {
    let net = shop(2);
    let found = find(&net, &cashier(&net, 1)).unwrap();
    let paths = diagram::arc_paths(&net);
    let labels = crate::labels::Kept::default().place(&net, &paths, |_| Vec2::new(80.0, 16.0));
    let outside = found.outside();
    for part in &found.parts {
        let bounds = part.bounds(&net, &outside, &labels);
        let own = part.places.iter().zip(&outside).filter(|(_, o)| !**o);
        for n in (part.transitions.iter().map(|&t| Node::Transition(t)))
            .chain(own.map(|(&p, _)| Node::Place(p)))
        {
            let label = labels.iter().find(|l| l.node == n).unwrap();
            assert!(bounds.contains_rect(label.rect));
        }
    }
}

#[test]
fn a_part_without_a_tick_stays_in_the_net() {
    let before = shop(3);
    let mut net = before.clone();
    let found = find(&net, &cashier(&net, 1)).unwrap();
    let objects = convert(&mut net, &found, &[true, false, true], "Cashier");
    assert_eq!(objects.len(), 2);
    assert_eq!(meaning(&net), meaning(&before));
    let loose = net.transitions.iter().filter(|t| t.object.is_none());
    assert_eq!(loose.count(), 2);
}

/// Arrivals into a line of `n` machines, the place between two the output of one and the
/// input of the next, each with its own free place.
fn line(n: u16) -> Net {
    let mut net = Net::new("Line");
    let source = net.add_place("P0", 1);
    let arrive = net.add_transition("T0", 0);
    let mut last = net.add_place("P1", 5);
    net.transitions[0].position[0] = 100.0;
    net.places[1].position[0] = 200.0;
    arc(&mut net, source, arrive, Direction::Input);
    arc(&mut net, source, arrive, Direction::Output);
    arc(&mut net, last, arrive, Direction::Output);
    for i in 1..=n {
        let x = f32::from(i) * 200.0;
        let t = net.add_transition(format!("T{i}"), i64::from(i));
        let free = net.add_place(format!("F{i}"), u64::from(i));
        let next = net.add_place(format!("P{}", i + 1), 0);
        net.transitions[t.0 as usize].position[0] = x + 100.0;
        net.places[next.0 as usize].position[0] = x + 200.0;
        net.places[free.0 as usize].position = [x + 100.0, if i % 2 == 0 { 120.0 } else { -120.0 }];
        arc(&mut net, last, t, Direction::Input);
        arc(&mut net, free, t, Direction::Input);
        arc(&mut net, free, t, Direction::Output);
        arc(&mut net, next, t, Direction::Output);
        last = next;
    }
    net.views = vec![View::Net];
    net.view = View::Net;
    net
}

/// All that is selected goes into the object: a place in two of them lies in the one it is
/// taken from, and the other has a reference to it.
#[test]
fn parts_in_a_chain_take_the_places_between_them() {
    let before = line(3);
    for first in 0..3_u32 {
        let t = TransitionId(first + 1);
        let mut nodes = vec![Node::Transition(t)];
        for a in before.arcs.iter().filter(|a| a.transition == t) {
            if !nodes.contains(&Node::Place(a.place)) {
                nodes.push(Node::Place(a.place));
            }
        }
        let found = find(&before, &nodes).unwrap();
        assert_eq!(found.parts.len(), 3);
        assert!(found.shares(&before, &[true; 3]));
        let mut net = before.clone();
        let objects = convert(&mut net, &found, &[true; 3], "Machine");
        assert_eq!(meaning(&net), meaning(&before));
        assert_eq!(net.templates[0].inputs.len(), 1, "the output");
        // Nothing is left outside but the arrivals, with a reference to the first queue.
        let loose: Vec<_> = net.places.iter().filter(|p| p.object.is_none()).collect();
        assert_eq!(loose.len(), 2);
        assert_eq!(loose[1].reference, Some(PlaceId(1)));
        for (i, &o) in objects.iter().enumerate() {
            let mine = net.places.iter().filter(|p| p.object == Some(o));
            let own = mine.clone().filter(|p| p.reference.is_none()).count();
            assert_eq!(mine.count(), 3);
            assert_eq!(own, if i == 2 { 3 } else { 2 });
        }
        for a in &net.arcs {
            assert_eq!(
                net.places[a.place.0 as usize].object,
                net.transitions[a.transition.0 as usize].object
            );
        }
        // The template says just what is there, and the frames lie in a row.
        let mut again = net.clone();
        assert!(templates::derive_all(&mut again).is_empty());
        assert_eq!(meaning(&again), meaning(&net));
        assert!(crate::views::overlaps(&net).is_empty());
        let y = |i: u32| net.transitions[i as usize].position[1];
        assert!((1..4).all(|i| (y(i) - y(0)).abs() < 0.1));
    }
}

/// A queue of several, selected, lies in the first of them.
#[test]
fn a_place_all_parts_share_lies_in_one_of_them() {
    let before = shop(3);
    let nodes = [
        cashier(&before, 2),
        vec![Node::Place(PlaceId(1)), Node::Place(PlaceId(2))],
    ]
    .concat();
    let found = find(&before, &nodes).unwrap();
    assert_eq!(found.parts.len(), 3);
    let mut net = before.clone();
    let objects = convert(&mut net, &found, &[true; 3], "Cashier");
    assert_eq!(meaning(&net), meaning(&before));
    let home = |p: usize| net.places[p].object;
    assert_eq!((home(1), home(2)), (Some(objects[0]), Some(objects[0])));
    let to_queue = |p: &&petri_core::Place| p.reference == Some(PlaceId(1));
    // Two cashiers and the arrivals.
    assert_eq!(net.places.iter().filter(to_queue).count(), 3);
    assert!(crate::views::overlaps(&net).is_empty());
    let mut again = net.clone();
    assert!(templates::derive_all(&mut again).is_empty());
    assert_eq!(meaning(&again), meaning(&net));
}

/// Two branches alike but for their delays: each is paired with its like.
#[test]
fn of_several_ways_the_one_with_equal_numbers_is_taken() {
    let mut net = Net::new("Pairs");
    for swapped in [false, true] {
        let start = net.add_place("Start", 1);
        let end = net.add_place("End", 0);
        for fast in [!swapped, swapped] {
            let t = net.add_transition("Way", 0);
            let value = if fast { 1.0 } else { 9.0 };
            net.transitions[t.0 as usize].delay = Delay::Constant { value };
            arc(&mut net, start, t, Direction::Input);
            arc(&mut net, end, t, Direction::Output);
        }
    }
    let nodes = [
        Node::Transition(TransitionId(0)),
        Node::Transition(TransitionId(1)),
        Node::Place(PlaceId(0)),
        Node::Place(PlaceId(1)),
    ];
    let found = find(&net, &nodes).unwrap();
    assert_eq!(found.parts.len(), 2);
    assert!(found.varying_names(&net, &[true; 2]).is_empty());
}

/// Weights and priorities differ; the arcs went through a loose reference place.
#[test]
fn weights_are_values_and_loose_references_go() {
    let mut before = shop(2);
    before.transitions[2].priority = 4;
    let n = before.arcs.len();
    before.arcs[n - 1].weight = 3;
    let reference = diagram::add_reference(&mut before, PlaceId(1), None);
    before.arcs[n - 4].place = reference;
    let found = find(&before, &cashier(&before, 1)).unwrap();
    assert_eq!(found.parts.len(), 2);
    let mut net = before.clone();
    convert(&mut net, &found, &[true; 2], "Cashier");
    assert_eq!(meaning(&net), meaning(&before));
    assert_eq!(net.templates[0].parameters.len(), 4);
    assert!(
        (net.places.iter()).all(|p| p.reference.is_none() || p.object.is_some()),
        "the reference nothing uses is gone"
    );
}

#[test]
fn names_lose_their_numbers_only_when_they_stay_apart() {
    let names = |list: &[&[&str]]| -> Vec<String> {
        let all: Vec<Vec<String>> = (list.iter())
            .map(|l| l.iter().map(|s| (*s).to_owned()).collect())
            .collect();
        common_names(&all)
    };
    assert_eq!(names(&[&["Free 1"], &["Free 2"]]), ["Free"]);
    assert_eq!(names(&[&["Free 1"], &["Free 1"]]), ["Free 1"]);
    assert_eq!(names(&[&["P1", "P2"], &["P3", "P4"]]), ["P1", "P2"]);
    assert_eq!(names(&[&["1"], &["2"]]), ["1"]);
    assert_eq!(names(&[&["Buffer"], &["Stock"]]), ["Buffer"]);
}
