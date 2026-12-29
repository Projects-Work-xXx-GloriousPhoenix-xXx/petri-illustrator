//! Instances follow their template.

use super::super::adopt::adopt_linked_copies;
use super::super::derive::derive_all;
use super::super::make::{Carried, from_object, remove_template};
use super::super::parameters::{set_parameter, template_value};
use super::super::{Removed, how_many, instances, place_instance, set_role, tidy_template};
use super::{bank, input_of, serve_of};
use crate::diagram;
use crate::diagram::{Node, add_place, add_transition, connect, make_object};
use eframe::egui::Pos2;
use petri_core::{
    ArcKindRegistry, Delay, Direction, Net, ObjectId, ParameterTarget, ParameterValue, PlaceId,
    TransitionId,
};

#[test]
fn a_template_from_an_object_has_its_references_as_inputs() {
    let (mut net, cashier, q1, _) = bank();
    let (index, carried) = from_object(&mut net, cashier).unwrap();
    assert_eq!(carried, Carried::default());
    let template = &net.templates[index];
    assert_eq!(template.name, "Cashier");
    assert_eq!(template.net.places.len(), 2);
    assert_eq!(template.inputs.len(), 1);
    assert!(template.net.places.iter().all(|p| p.reference.is_none()));
    // The object is the first instance, still connected to the same queue.
    assert_eq!(instances(&net, "Cashier"), [cashier]);
    assert_eq!(net.resolve(input_of(&net, cashier)), q1);
    net.validate(&ArcKindRegistry::with_builtins()).unwrap();
}

#[test]
fn an_arc_to_an_outside_place_becomes_an_input() {
    let mut net = Net::new("arcs");
    let outside = add_place(&mut net, Pos2::new(0.0, 0.0));
    let t = add_transition(&mut net, Pos2::new(100.0, 0.0));
    let inner = add_place(&mut net, Pos2::new(200.0, 0.0));
    let o = make_object(&mut net, &[t, inner]);
    connect(&mut net, outside, t, "standard");
    connect(&mut net, t, inner, "standard");
    let (index, _) = from_object(&mut net, o).unwrap();
    assert_eq!(net.templates[index].inputs.len(), 1);
    let Node::Place(outside) = outside else {
        unreachable!()
    };
    assert_eq!(net.resolve(input_of(&net, o)), outside);
    assert_eq!(net.arcs.len(), 2);
    net.validate(&ArcKindRegistry::with_builtins()).unwrap();
}

#[test]
fn instances_follow_their_template_and_keep_their_own() {
    let (mut net, cashier, q1, q2) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    assert_eq!(net.objects[second.0 as usize].name, "Cashier 1");
    // The new instance's input is not connected yet; connect it to the second queue.
    let input = input_of(&net, second);
    assert_eq!(net.places[input.0 as usize].reference, None);
    net.places[input.0 as usize].reference = Some(q2);

    // Edit the template: a new delay and a new place with an arc.
    let template = &mut net.templates[index];
    template.net.transitions[0].delay = Delay::Exponential { mean: 3.0 };
    let extra = template.net.add_place("Extra", 0);
    template.net.add_output(TransitionId(0), extra, 2);
    tidy_template(template);
    let removed = derive_all(&mut net);
    assert!(removed.is_empty());

    for o in [cashier, second] {
        assert_eq!(diagram::members(&net, o).len(), 4);
        let serve = serve_of(&net, o);
        assert_eq!(
            net.transitions[serve.0 as usize].delay,
            Delay::Exponential { mean: 3.0 }
        );
        assert_eq!(net.arcs.iter().filter(|a| a.transition == serve).count(), 3);
    }
    assert_eq!(net.resolve(input_of(&net, cashier)), q1);
    assert_eq!(net.resolve(input_of(&net, second)), q2);
    // Deriving again changes nothing.
    let before = net.clone();
    derive_all(&mut net);
    assert_eq!(net, before);
    net.validate(&ArcKindRegistry::with_builtins()).unwrap();
}

#[test]
fn instances_take_probabilities_and_bindings_of_their_template() {
    let (mut net, cashier, _, _) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    net.symbols.push(petri_core::Symbol {
        name: "service".into(),
        value: 7.0,
    });
    let template = &mut net.templates[index];
    let serve = &mut template.net.transitions[0];
    serve.probability = 0.5;
    serve.delay = Delay::Exponential { mean: 1.0 };
    serve.symbols.delay = Some("service".into());
    tidy_template(template);
    derive_all(&mut net);
    for o in [cashier, second] {
        let serve = &net.transitions[serve_of(&net, o).0 as usize];
        assert_eq!(serve.delay, Delay::Exponential { mean: 7.0 });
        assert!((serve.probability - 0.5).abs() < 1e-12);
    }

    // A new value of the parameter reaches every instance.
    net.symbols[0].value = 2.0;
    derive_all(&mut net);
    for o in [cashier, second] {
        let serve = &net.transitions[serve_of(&net, o).0 as usize];
        assert_eq!(serve.delay, Delay::Exponential { mean: 2.0 });
    }
}

/// Where a number is from goes along into the template, its instances and copies of nodes.
#[test]
fn numbers_of_tokens_go_along_with_the_nodes() {
    use petri_core::{NumberSource, Numbers, PerUnit};
    let (mut net, cashier, q1, _) = bank();
    net[q1].numbers = Some(Numbers::default());
    let serve = serve_of(&net, cashier);
    let queue = net.arcs[0].place;
    net[serve].per_unit = Some(PerUnit {
        factor: 2.0,
        of: Some(queue),
    });
    let done = net.arcs[1].place;
    net[done].numbers = Some(Numbers::default());
    net.arcs[1].number = Some(NumberSource::Of(queue));
    let copy =
        diagram::duplicate_object(&mut net, cashier, eframe::egui::Vec2::new(0.0, 300.0)).unwrap();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    derive_all(&mut net);
    let pattern = &net.templates[index].net;
    for (net, serve) in [cashier, copy, second]
        .map(|o| (&net, serve_of(&net, o)))
        .into_iter()
        .chain([(pattern, TransitionId(0))])
    {
        let from = net.inputs(serve).next().unwrap().place;
        assert_eq!(net[serve].per_unit.as_ref().unwrap().of, Some(from));
        let put = net.outputs(serve).next().unwrap();
        assert_eq!(put.number, Some(NumberSource::Of(from)));
        assert!(net[put.place].numbers.is_some());
    }
}

#[test]
fn parameters_take_each_instance_value() {
    let (mut net, cashier, ..) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    let second = place_instance(&mut net, index, Pos2::new(300.0, 300.0)).unwrap();
    let template = &mut net.templates[index];
    let role = template.net.transitions[0].role.unwrap();
    let place = template
        .net
        .places
        .iter()
        .find(|p| !template.inputs.contains(&p.role.unwrap()))
        .unwrap()
        .role
        .unwrap();
    set_parameter(
        template,
        ParameterTarget::Delay { transition: role },
        &[],
        true,
    );
    let weight = ParameterTarget::Weight {
        place,
        transition: role,
        direction: Direction::Output,
    };
    set_parameter(template, weight, &[], true);
    assert_eq!(template.parameters[0].name, "T1 delay");
    assert_eq!(
        template_value(template, &template.parameters[1]),
        Some(ParameterValue::Number(1))
    );
    let delay = template.parameters[0].name.clone();
    let w = template.parameters[1].name.clone();
    let values = &mut net.objects[second.0 as usize].values;
    values.insert(delay, ParameterValue::Delay(Delay::Constant { value: 7.0 }));
    values.insert(w, ParameterValue::Number(3));
    derive_all(&mut net);

    let serve = serve_of(&net, second);
    assert_eq!(
        net.transitions[serve.0 as usize].delay,
        Delay::Constant { value: 7.0 }
    );
    let out = net
        .arcs
        .iter()
        .find(|a| a.transition == serve && a.direction == Direction::Output)
        .unwrap();
    assert_eq!(out.weight, 3);
    // The first instance keeps the template's values.
    let serve = serve_of(&net, cashier);
    assert_eq!(
        net.transitions[serve.0 as usize].delay,
        Delay::Constant { value: 0.0 }
    );
}

#[test]
fn removing_a_template_leaves_plain_objects() {
    let (mut net, cashier, ..) = bank();
    let (index, _) = from_object(&mut net, cashier).unwrap();
    remove_template(&mut net, index);
    assert!(net.templates.is_empty());
    assert_eq!(net.objects[cashier.0 as usize].template, None);
    assert_eq!(diagram::members(&net, cashier).len(), 3);
}

#[test]
fn linked_copies_of_older_files_get_a_template() {
    let (mut net, cashier, ..) = bank();
    net.objects[cashier.0 as usize].template = Some("Old".into());
    for (role, node) in diagram::members(&net, cashier).into_iter().enumerate() {
        set_role(&mut net, node, Some(u32::try_from(role).unwrap()));
    }
    let before = net.clone();
    adopt_linked_copies(&mut net);
    assert_eq!(net.templates.len(), 1);
    assert_eq!(net.templates[0].inputs.len(), 1);
    derive_all(&mut net);
    // Nothing moves or changes: the copy already is what the template says.
    assert_eq!(net.places, before.places);
    assert_eq!(net.arcs, before.arcs);
}

#[test]
fn removed_nodes_shift_the_ids_after_them() {
    let removed = Removed {
        places: vec![PlaceId(1), PlaceId(3)],
        transitions: Vec::new(),
        objects: Vec::new(),
    };
    assert_eq!(
        removed.remap(Node::Place(PlaceId(0))),
        Some(Node::Place(PlaceId(0)))
    );
    assert_eq!(removed.remap(Node::Place(PlaceId(1))), None);
    assert_eq!(
        removed.remap(Node::Place(PlaceId(4))),
        Some(Node::Place(PlaceId(2)))
    );
    let mut more = Removed {
        places: vec![PlaceId(1)],
        transitions: Vec::new(),
        objects: Vec::new(),
    };
    // Then place 1 of what is left: place 2 before.
    more.extend(Removed {
        places: vec![PlaceId(1)],
        transitions: Vec::new(),
        objects: Vec::new(),
    });
    assert_eq!(more.places, [PlaceId(1), PlaceId(2)]);
    // Objects too, by their ids before.
    let gone = Removed {
        objects: vec![ObjectId(1), ObjectId(4)],
        ..Removed::default()
    };
    assert_eq!(gone.remap_object(ObjectId(0)), Some(ObjectId(0)));
    assert_eq!(gone.remap_object(ObjectId(1)), None);
    assert_eq!(gone.remap_object(ObjectId(5)), Some(ObjectId(3)));
}

#[test]
fn an_object_of_many_copies_is_as_many_instances() {
    let (mut net, cashier, ..) = bank();
    from_object(&mut net, cashier).unwrap();
    assert_eq!(how_many(&net, "Cashier"), 1);
    net.objects[cashier.0 as usize].count = 4;
    assert_eq!(how_many(&net, "Cashier"), 4);
    // Inside a counted object it is there in every copy of that one.
    let hall = net.add_object("Hall", 0);
    net.objects[hall.0 as usize].count = 3;
    net.objects[cashier.0 as usize].parent = Some(hall);
    assert_eq!(how_many(&net, "Cashier"), 12);
    assert_eq!(how_many(&net, "Queue"), 0);
}
