//! Files written by earlier versions keep opening. A file here is never changed: when the format
//! gains something, a new file is added beside the old ones.

use petri_core::{ArcKindRegistry, Net};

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
