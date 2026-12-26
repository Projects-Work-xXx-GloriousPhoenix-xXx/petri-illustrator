//! Tests of [`super`].

use super::columns::{
    Column, Item, bound, columns, fill, link_in_turn, parse_list, set_differs, set_value, target,
    value,
};
use crate::diagram::Selection;
use crate::{diagram, templates};
use eframe::egui::Vec2;
use petri_core::{Delay, Net, ObjectId, Parameter, ParameterTarget, ParameterValue, PlaceId};

/// Outputs 1 to 4 and a port ×4 that sends to one of them after `t`.
pub(crate) fn ports() -> (Net, ObjectId, PlaceId) {
    let mut net = Net::new("n");
    for n in 1..=4 {
        net.add_place(format!("Output {n}"), 0);
    }
    let port = net.add_object("Port", 0);
    let ready = net.add_place("Ready", 1);
    let out = net.add_place("Out", 0);
    let send = net.add_transition("Send", 0);
    for p in [ready, out] {
        net.places[p.0 as usize].object = Some(port);
    }
    net.transitions[send.0 as usize].object = Some(port);
    net.add_input(ready, send, 1, "standard");
    net.add_output(send, ready, 1);
    net.add_output(send, out, 1);
    net.places[out.0 as usize].reference = Some(PlaceId(1));
    let (index, _) = templates::from_object(&mut net, port).unwrap();
    let template = &mut net.templates[index];
    let role = template.net.transitions[0].role.unwrap();
    template.parameters.push(Parameter {
        name: "t".to_owned(),
        target: ParameterTarget::Delay { transition: role },
        objects: Vec::new(),
    });
    templates::derive_all(&mut net);
    net.objects[port.0 as usize].count = 4;
    let out = (net.places.iter())
        .position(|p| p.object == Some(port) && p.reference.is_some())
        .map(diagram::place_id)
        .unwrap();
    (net, port, out)
}

#[test]
fn lists_are_read_with_points_and_commas() {
    let mut net = Net::new("n");
    let list = |net: &Net, s| parse_list(net, s).unwrap_or_default();
    let n = |all: &[f64]| all.iter().map(|&n| Item::Number(n)).collect::<Vec<_>>();
    assert_eq!(list(&net, "2,3,4"), n(&[2.0, 3.0, 4.0]));
    assert_eq!(list(&net, " 2; 3,5;4.25 "), n(&[2.0, 3.5, 4.25]));
    assert_eq!(list(&net, "2, 3, 4,"), n(&[2.0, 3.0, 4.0]));
    assert_eq!(parse_list(&net, "2 t1"), None);
    net.symbols.push(petri_core::Symbol {
        name: "t1".to_owned(),
        value: 7.0,
    });
    let mixed = [Item::Number(2.0), Item::Symbol("t1".to_owned())];
    assert_eq!(list(&net, "2, t1"), mixed);
}

#[test]
fn the_table_gives_copies_values_and_places() {
    let (mut net, port, out) = ports();
    let t = Column::Parameter("t".to_owned());
    assert_eq!(columns(&net, port), [t.clone(), Column::Place(out)]);
    assert!(!net.copies_differ(port));

    set_differs(&mut net, port, &t, true);
    fill(
        &mut net,
        port,
        "t",
        &[2.0, 3.5, 4.0, 5.0, 6.0].map(Item::Number),
    );
    set_differs(&mut net, port, &Column::Place(out), true);
    assert!(link_in_turn(&mut net, port, out));
    let names: Vec<_> = (0..4)
        .map(|k| net.place_name(target(&net, out, k)).to_owned())
        .collect();
    assert_eq!(names, ["Output 2", "Output 3", "Output 4", "Output 1"]);
    let mean = |net: &Net, k| match value(net, port, "t", k) {
        Some(ParameterValue::Delay(d)) => d.mean(),
        _ => f64::NAN,
    };
    assert_eq!([0, 1, 2, 3].map(|k| mean(&net, k)), [2.0, 3.5, 4.0, 5.0]);

    // The template keeps the instance as it is, and the run has four different ports.
    templates::derive_all(&mut net);
    let registry = petri_core::ArcKindRegistry::with_builtins();
    net.validate(&registry).unwrap();
    let mut run = petri_sim::Simulation::new(&net, &registry, 1).unwrap();
    run.run_until(20.5, &registry).unwrap();
    let marking = run.marking();
    let tokens: Vec<u64> = (0..4).map(|p| marking.get(PlaceId(p)).unwrap()).collect();
    assert_eq!(tokens, [4, 10, 5, 5]);

    // The first row is the object itself.
    assert_eq!(
        net.objects[port.0 as usize].values["t"],
        ParameterValue::Delay(Delay::Constant { value: 2.0 })
    );
    set_differs(&mut net, port, &t, false);
    set_differs(&mut net, port, &Column::Place(out), false);
    assert!(net.objects[port.0 as usize].copies.is_empty());
    assert!(!net.copies_differ(port));
}

/// T = {t1, t2, t3, t4}: the copies follow the model parameters.
#[test]
fn values_of_copies_may_be_model_parameters() {
    let (mut net, port, _) = ports();
    for n in 1..=4 {
        net.symbols.push(petri_core::Symbol {
            name: format!("t{n}"),
            value: f64::from(n),
        });
    }
    let items = parse_list(&net, "t1, t2, t3, t4").unwrap();
    fill(&mut net, port, "t", &items);
    net.symbols[0].value = 10.0;
    net.symbols[2].value = 30.0;
    assert!(net.rename_symbol("t2", "second"));
    templates::derive_all(&mut net);
    let mean = |net: &Net, k| match value(net, port, "t", k) {
        Some(ParameterValue::Delay(d)) => d.mean(),
        _ => f64::NAN,
    };
    assert_eq!([0, 1, 2, 3].map(|k| mean(&net, k)), [10.0, 2.0, 30.0, 4.0]);
    assert_eq!(net.transitions[0].delay, Delay::Constant { value: 10.0 });
    assert_eq!(bound(&net, port, "t", 1).unwrap(), "second");
    assert_eq!(net.uses_of_symbol("second").count(), 1);
    // A number typed over one frees it; a removed one leaves its value.
    set_value(
        &mut net,
        port,
        "t",
        1,
        ParameterValue::Delay(Delay::Constant { value: 5.0 }),
    );
    assert_eq!(bound(&net, port, "t", 1), None);
    net.remove_symbol("t3");
    templates::derive_all(&mut net);
    assert_eq!([0, 1, 2, 3].map(|k| mean(&net, k)), [10.0, 5.0, 30.0, 4.0]);
    let registry = petri_core::ArcKindRegistry::with_builtins();
    net.validate(&registry).unwrap();
    net.symbols[0].value = -1.0;
    assert!(net.validate(&registry).is_err());
}

#[test]
fn the_places_of_copies_follow_edits() {
    let (mut net, port, out) = ports();
    set_differs(&mut net, port, &Column::Place(out), true);
    link_in_turn(&mut net, port, out);
    // The whole model copied beside itself: its copy goes to the places of the copy.
    let all: Vec<Selection> = diagram::nodes(&net).map(Selection::Node).collect();
    let before = net.places.len();
    let fragment = diagram::extract(&net, &all);
    diagram::merge(&mut net, &fragment, Vec2::splat(500.0));
    let copy = diagram::place_id(before + out.0 as usize);
    let at = |net: &Net, p, k| target(net, p, k).0 as usize;
    assert_eq!(at(&net, copy, 1), before + at(&net, out, 1));
    // The port alone copied: it goes where the first does.
    let twin = diagram::duplicate_object(&mut net, port, Vec2::splat(900.0)).unwrap();
    let same = (net.places.iter())
        .position(|p| p.object == Some(twin) && p.reference.is_some())
        .map(diagram::place_id)
        .unwrap();
    assert_eq!(target(&net, same, 1), target(&net, out, 1));
    // Lines to the three other places too, and an arc to each in the plain net.
    assert_eq!(net.other_references(out).len(), 3);
    let (net, _, out) = {
        let (mut net, port, out) = ports();
        set_differs(&mut net, port, &Column::Place(out), true);
        link_in_turn(&mut net, port, out);
        (net, port, out)
    };
    let drawing = crate::links::drawing(&net, &diagram::frames(&net));
    assert_eq!(
        drawing.lines.iter().filter(|l| l.reference == out).count(),
        4
    );
    let plain = crate::export::fused(&net);
    for p in 0..4 {
        assert!(plain.arcs.iter().any(|a| a.place == PlaceId(p)));
    }
}
