//! Files written by earlier versions keep opening. A file here is never changed: when the format
//! gains something, a new file is added beside the old ones.

use petri_core::{ArcKindRegistry, Delay, Net, NumberSource, TakenFirst};

fn valid(net: &Net) {
    net.validate(&ArcKindRegistry::with_builtins())
        .expect("a valid net");
}

#[test]
fn the_first_json_opens() {
    let net = petri_io::from_json(include_str!("files/0.1-first.json")).expect("opens");
    valid(&net);
    let tokens: Vec<u64> = net.places.iter().map(|p| p.initial_tokens).collect();
    assert_eq!(tokens, [3, 0]);
    let priorities: Vec<i64> = net.transitions.iter().map(|t| t.priority).collect();
    assert_eq!(priorities, [2, 0]);
    assert_eq!(net.arcs[2].kind, "inhibitor");
    assert_eq!(net.arcs[1].weight, 2);
}

#[test]
fn a_model_of_objects_of_1_0_opens_the_same_from_both_formats() {
    let read = petri_io::from_pnml(include_str!("files/1.0-objects.pnml")).expect("opens");
    assert_eq!(read.warnings, Vec::<String>::new());
    valid(&read.net);
    let json = petri_io::from_json(include_str!("files/1.0-objects.json")).expect("opens");
    assert_eq!(read.net, json);
    let written = petri_io::from_pnml(&petri_io::to_pnml(&json)).expect("opens");
    assert_eq!(written.net, json);
}

#[test]
fn numbers_all_tokens_and_times_of_1_6_open_the_same_from_both_formats() {
    let read = petri_io::from_pnml(include_str!("files/1.6-numbers.pnml")).expect("opens");
    assert_eq!(read.warnings, Vec::<String>::new());
    valid(&read.net);
    let net = petri_io::from_json(include_str!("files/1.6-numbers.json")).expect("opens");
    assert_eq!(read.net, net);
    let numbers = net.places[1].numbers.as_ref().expect("numbers");
    assert_eq!(numbers.first, TakenFirst::Smallest);
    assert_eq!(numbers.initial, [5.0, 12.5]);
    let per_unit = net.transitions[1].per_unit.as_ref().expect("by the number");
    assert_eq!(per_unit.factor, 2.0);
    let sources: Vec<_> = net.arcs.iter().filter_map(|a| a.number.clone()).collect();
    let law = Delay::Uniform {
        mean: 10.0,
        spread: 4.0,
    };
    let from_queue = NumberSource::Of(net.arcs[2].place);
    assert_eq!(sources, [NumberSource::Law(law), from_queue]);
    assert_eq!(net.arcs.iter().filter(|a| a.kind == "all").count(), 2);
    assert_eq!(net.token_times.len(), 1);
    assert_eq!(net.token_times[0].name, "Handling");
    let written = petri_io::from_pnml(&petri_io::to_pnml(&net)).expect("opens");
    assert_eq!(written.net, net);
}
