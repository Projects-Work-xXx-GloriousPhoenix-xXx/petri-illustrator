//! Tokens with a number.

use crate::Simulation;
use petri_core::{
    ArcKindRegistry, Delay, Net, NumberSource, Numbers, PerUnit, PlaceId, TakenFirst,
};

/// Messages of the lengths `numbers`, served one after another for twice their length.
fn messages(numbers: &[f64], first: TakenFirst) -> Net {
    let mut net = Net::new("messages");
    let queue = net.add_place("queue", numbers.len() as u64);
    let free = net.add_place("free", 1);
    let done = net.add_place("done", 0);
    net.places[queue.0 as usize].numbers = Some(Numbers {
        first,
        initial: numbers.to_vec(),
    });
    net.places[done.0 as usize].numbers = Some(Numbers::default());
    let send = net.add_transition("send", 0);
    net.add_input(free, send, 1, "standard");
    net.add_input(queue, send, 1, "standard");
    net.add_output(send, free, 1);
    net.add_output(send, done, 1);
    net.transitions[0].per_unit = Some(PerUnit {
        factor: 2.0,
        of: None,
    });
    net
}

fn numbers(run: &Simulation, place: u32) -> Vec<f64> {
    (run.numbers_in(PlaceId(place), &|_| 0).unwrap().iter())
        .flat_map(|&(count, number, _)| (0..count).map(move |_| number))
        .collect()
}

#[test]
fn the_order_and_the_delay_go_by_the_number() {
    let registry = ArcKindRegistry::with_builtins();
    for (first, sent) in [
        (TakenFirst::Arrival, [3.0, 1.0, 2.0]),
        (TakenFirst::Smallest, [1.0, 2.0, 3.0]),
        (TakenFirst::Largest, [3.0, 2.0, 1.0]),
    ] {
        let net = messages(&[3.0, 1.0, 2.0], first);
        let mut run = Simulation::new(&net, &registry, 1).unwrap();
        let mut time = 0.0;
        for k in 0..3 {
            time += 2.0 * sent[k];
            run.run_until(time, &registry).unwrap();
            assert_eq!(numbers(&run, 2), sent[..=k], "{first:?} at {time}");
        }
    }
}

/// An arc may take the number of either of two tokens, or a new one; a batch keeps those of all.
#[test]
fn an_output_arc_says_where_the_number_is_from() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = Net::new("");
    let places: Vec<PlaceId> = (0..6).map(|_| net.add_place("", 0)).collect();
    for p in &mut net.places {
        p.numbers = Some(Numbers::default());
    }
    for (i, initial) in [(0, vec![5.0, 6.0, 7.0]), (1, vec![9.0])] {
        net.places[i].initial_tokens = initial.len() as u64;
        net.places[i].numbers.as_mut().unwrap().initial = initial;
    }
    let t = net.add_transition("", 0);
    net.add_input(places[0], t, 3, "standard");
    net.add_input(places[1], t, 1, "standard");
    for (i, weight) in [(2, 3), (3, 1), (4, 2), (5, 1)] {
        net.add_output(t, places[i], weight);
    }
    net.arcs[3].number = Some(NumberSource::Of(places[1]));
    net.arcs[4].number = Some(NumberSource::Law(Delay::Constant { value: 4.0 }));
    // Not a place it takes from: as if none were chosen.
    net.arcs[5].number = Some(NumberSource::Of(places[4]));
    let mut run = Simulation::new(&net, &registry, 1).unwrap();
    run.run_until(1.0, &registry).unwrap();
    assert_eq!(numbers(&run, 2), [5.0, 6.0, 7.0]);
    assert_eq!(numbers(&run, 3), [9.0]);
    assert_eq!(numbers(&run, 4), [4.0, 4.0]);
    assert_eq!(numbers(&run, 5), [5.0]);
    // Without the first place the others move down, and what is chosen with them.
    net.remove_place(places[2]).unwrap();
    assert_eq!(net.arcs[2].number, Some(NumberSource::Of(places[1])));
    net.remove_place(places[1]).unwrap();
    assert_eq!(net.arcs[1].number, None);
}

/// Every copy of an object takes the numbers of its own tokens, coloured ones too.
#[test]
fn copies_and_colours_have_numbers_of_their_own() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = messages(&[3.0, 1.0], TakenFirst::Smallest);
    net.colours = vec![petri_core::TokenColour {
        name: "red".into(),
        color: petri_core::Rgb([255, 0, 0]),
    }];
    net.places[0].initial_tokens = 1;
    net.places[0].coloured = [("red".into(), 1)].into();
    for arc in [1, 3] {
        net.arcs[arc].colours.any = true;
    }
    net.arcs[3].number = Some(NumberSource::Of(PlaceId(0)));
    net.transitions[0].per_unit.as_mut().unwrap().of = Some(PlaceId(0));
    let o = net.add_object("", 0);
    net.objects[0].count = 3;
    net.places.iter_mut().for_each(|p| p.object = Some(o));
    net.transitions[0].object = Some(o);
    let mut run = Simulation::new(&net, &registry, 1).unwrap();
    run.run_until(100.0, &registry).unwrap();
    for copy in 0..3 {
        let all = run.numbers_in(PlaceId(2), &|_| copy).unwrap();
        assert_eq!(all.len(), 2);
        // The plain token has the first number, the red one the second.
        assert!(
            all.contains(&(1, 3.0, 0)) && all.contains(&(1, 1.0, 1)),
            "{all:?}"
        );
    }
    let ends = run.statistics().transitions[0].ends;
    assert_eq!(ends, 6);
}

/// With a hold arc an interrupted token goes back before those with the same number.
#[test]
fn an_interrupted_token_goes_back_to_its_place() {
    let registry = ArcKindRegistry::with_builtins();
    let mut net = messages(&[4.0, 2.0, 3.0], TakenFirst::Smallest);
    let works = net.add_place("works", 1);
    let broken = net.add_place("broken", 0);
    let stop = net.add_transition("stop", -1);
    net.transitions[stop.0 as usize].delay = Delay::Constant { value: 1.0 };
    let clock = net.add_place("clock", 1);
    net.add_input(clock, stop, 1, "standard");
    let tick = net.add_place("tick", 0);
    net.add_output(stop, tick, 1);
    let break_down = net.add_transition("break down", 5);
    net.add_input(tick, break_down, 1, "standard");
    net.add_input(works, break_down, 1, "standard");
    net.add_output(break_down, broken, 1);
    net.add_input(works, petri_core::TransitionId(0), 1, "hold");
    let mut run = Simulation::new(&net, &registry, 1).unwrap();
    run.run_until(50.0, &registry).unwrap();
    assert_eq!(numbers(&run, 0), [2.0, 3.0, 4.0]);
    assert!(numbers(&run, 2).is_empty());
}
